// Accounts: scrypt passwords, signed access tokens (the JWT shape the app
// reads its `userId` and `exp` from) and refresh tokens kept as hashes.

import { createCipheriv, createDecipheriv, createHmac, randomBytes, scrypt, timingSafeEqual } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import type { IncomingMessage } from "node:http";
import { join } from "node:path";
import { promisify } from "node:util";
import { config } from "./config.ts";
import { db, type Row } from "./db.ts";
import { ApiError, type Ctx } from "./http.ts";
import { parseJson, sha256, shortId } from "./util.ts";

const derive = promisify(scrypt) as (password: string, salt: Buffer, length: number) => Promise<Buffer>;
export const ACCESS_SECONDS = 24 * 60 * 60;
const SESSION_MS = 180 * 24 * 60 * 60 * 1000;

const secretFile = join(config.dataDir, "secret");
if (!existsSync(secretFile)) writeFileSync(secretFile, randomBytes(32).toString("hex"), { mode: 0o600 });
let secret = Buffer.from(readFileSync(secretFile, "utf8").trim(), "hex");
if (secret.length < 32) throw new Error(`${secretFile} is damaged: delete it (everyone signs in again)`);

const hmac = (text: string) => createHmac("sha256", secret).update(text).digest("base64url");
export function safeEqual(a: string, b: string) {
  const left = Buffer.from(sha256(a));
  return timingSafeEqual(left, Buffer.from(sha256(b)));
}

/** A signature over parts of a URL (uploads and private downloads). */
export const signature = (...parts: (string | number)[]) => hmac(`url|${JSON.stringify(parts)}`);

/** Keeps a key of an outside service unreadable in the database and its backups. */
const sealKeyOf = () => createHmac("sha256", secret).update("seal").digest();
let sealKey = sealKeyOf();
/** The secret of the server whose accounts were moved here. */
export function adoptSecret(hex: string) {
  writeFileSync(secretFile, hex, { mode: 0o600 });
  secret = Buffer.from(hex, "hex");
  sealKey = sealKeyOf();
}
export function seal(text: string): string {
  const nonce = randomBytes(12);
  const cipher = createCipheriv("aes-256-gcm", sealKey, nonce);
  const body = Buffer.concat([cipher.update(text, "utf8"), cipher.final()]);
  return Buffer.concat([nonce, cipher.getAuthTag(), body]).toString("base64url");
}
/** The sealed text, or null when the server's secret changed. */
export function open(sealed: string): string | null {
  try {
    const all = Buffer.from(sealed, "base64url");
    const decipher = createDecipheriv("aes-256-gcm", sealKey, all.subarray(0, 12), { authTagLength: 16 });
    decipher.setAuthTag(all.subarray(12, 28));
    return Buffer.concat([decipher.update(all.subarray(28)), decipher.final()]).toString("utf8");
  } catch {
    return null;
  }
}

const HEADER = Buffer.from(JSON.stringify({ alg: "HS256", typ: "JWT" })).toString("base64url");

export function signToken(userId: string, seconds: number, use: "access" | "realtime") {
  const now = Math.floor(Date.now() / 1000);
  const payload = Buffer.from(JSON.stringify({ userId, use, iat: now, exp: now + seconds })).toString("base64url");
  return `${HEADER}.${payload}.${hmac(`jwt|${HEADER}.${payload}`)}`;
}

/** The token's user, or null. `lateSeconds` accepts one that expired a little ago. */
export function readToken(token: string, use: "access" | "realtime", lateSeconds = 0): string | null {
  const [header, payload, sign] = token.split(".");
  if (!header || !payload || !sign || !safeEqual(sign, hmac(`jwt|${header}.${payload}`))) return null;
  const claims = parseJson<Row>(Buffer.from(payload, "base64url").toString("utf8"), {});
  if (claims.use !== use || typeof claims.userId !== "string") return null;
  if (!(claims.exp + lateSeconds > Date.now() / 1000)) return null;
  return db.get("SELECT 1 FROM users WHERE id = ?", claims.userId) ? claims.userId : null;
}

const bearer = (req: IncomingMessage) => /^Bearer (.+)$/.exec(String(req.headers.authorization ?? ""))?.[1] ?? "";
export const identify = (req: IncomingMessage) => readToken(bearer(req), "access");
/** The app doesn't refresh its token for calls it makes signed out too. */
export const identifyLate = (req: IncomingMessage) => readToken(bearer(req), "access", 90 * 24 * 60 * 60);

export function requireUser(ctx: Ctx): string {
  if (!ctx.userId) throw new ApiError(401, "auth/unauthorized");
  return ctx.userId;
}

export async function hashPassword(password: string) {
  const salt = randomBytes(16);
  return `${salt.toString("hex")}:${(await derive(password, salt, 64)).toString("hex")}`;
}

async function checkPassword(password: string, stored: string) {
  const [salt, hash] = stored.split(":");
  const wanted = Buffer.from(hash ?? "", "hex");
  const given = await derive(password, Buffer.from(salt ?? "", "hex"), 64);
  return wanted.length === given.length && timingSafeEqual(wanted, given);
}

const NOBODY = await hashPassword(randomBytes(16).toString("hex"));

export function startSession(userId: string) {
  const refreshToken = randomBytes(32).toString("base64url");
  const now = Date.now();
  db.run("DELETE FROM sessions WHERE used_at < ?", now - SESSION_MS);
  db.run("INSERT INTO sessions VALUES (?, ?, ?, ?)", sha256(refreshToken), userId, now, now);
  return { accessToken: signToken(userId, ACCESS_SECONDS, "access"), refreshToken, expiresIn: ACCESS_SECONDS };
}

export function refreshSession(refreshToken: string) {
  const hash = sha256(refreshToken);
  const session = db.get("SELECT * FROM sessions WHERE token_hash = ? AND used_at > ?", hash, Date.now() - SESSION_MS);
  if (!session) throw new ApiError(401, "auth/invalid-refresh-token");
  db.run("UPDATE sessions SET used_at = ? WHERE token_hash = ?", Date.now(), hash);
  return { accessToken: signToken(session.user_id, ACCESS_SECONDS, "access"), expiresIn: ACCESS_SECONDS };
}

export function validatePassword(password: unknown): string {
  if (typeof password !== "string" || password.length < 8 || password.length > 200) {
    throw new ApiError(400, "auth/weak-password");
  }
  return password;
}

export function validateEmail(email: unknown): string | null {
  const text = typeof email === "string" ? email.trim() : "";
  if (!text) return null;
  if (text.length > 200 || !/^[^\s@]+@[^\s@]+$/.test(text)) throw new ApiError(400, "auth/bad-email");
  return text;
}

export async function signUp(input: { username: string; email: unknown; password: unknown }) {
  const username = input.username.trim();
  if (!/^[\p{L}\p{N}_.-]{3,24}$/u.test(username)) throw new ApiError(400, "auth/bad-username");
  const email = validateEmail(input.email);
  const password = await hashPassword(validatePassword(input.password));
  if (db.get("SELECT 1 FROM users WHERE username = ? OR email = ?", username, email)) {
    throw new ApiError(409, "auth/already-used");
  }
  const id = shortId();
  const first = !db.get("SELECT 1 FROM users LIMIT 1");
  db.run(
    "INSERT INTO users (id, username, email, password, display_name, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    id, username, email, password, username, Date.now(),
  );
  // Whoever sets the server up answers its support
  if (first) db.run("INSERT INTO admins VALUES (?)", id);
  return id;
}

export async function signIn(login: string, password: string): Promise<string> {
  const user = db.get("SELECT id, password FROM users WHERE username = ? OR email = ?", login.trim(), login.trim());
  const matches = await checkPassword(password.slice(0, 200), user?.password ?? NOBODY);
  if (!user || !matches) throw new ApiError(401, "auth/wrong-credentials");
  return user.id;
}

/** Sets a new password and signs every device out. */
export async function setPassword(userId: string, password: unknown) {
  const hash = await hashPassword(validatePassword(password));
  db.tx(() => {
    db.run("UPDATE users SET password = ? WHERE id = ?", hash, userId);
    db.run("DELETE FROM sessions WHERE user_id = ?", userId);
  });
}
