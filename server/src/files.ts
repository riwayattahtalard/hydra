// Files on disk. Public images live under random names; saves are private and
// go through signed URLs that expire, as the app expects from a storage bucket.

import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync } from "node:fs";
import { mkdir, readdir, rename, rm, stat, writeFile } from "node:fs/promises";
import { dirname, extname, join } from "node:path";
import { Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { signature, safeEqual } from "./auth.ts";
import { config } from "./config.ts";
import { ApiError, HANDLED, route, type Ctx } from "./http.ts";
import { longId } from "./util.ts";

const root = join(config.dataDir, "files");
/** Each has a folder per account. Only `images` are public. */
export const FILE_KINDS = ["saves", "emulation", "images", "private"];
const URL_MS = 60 * 60 * 1000;
const KEY = /^[A-Za-z0-9]+(?:[/._-][A-Za-z0-9]+)*$/;
const TYPES: Record<string, string> = {
  ".png": "image/png", ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".gif": "image/gif", ".webp": "image/webp",
};

export function pathOf(key: string) {
  if (!KEY.test(key)) throw new ApiError(400, "file/bad-key");
  return join(root, key);
}
export const fileExists = (key: string) => existsSync(pathOf(key));
export const removeFile = (key: string) => rm(pathOf(key), { force: true });

/** A signed URL to PUT exactly `size` bytes at `key`. */
export function uploadUrl(base: string, key: string, size: number, sha256 = "") {
  const expires = Date.now() + URL_MS;
  const sign = signature("put", key, size, sha256, expires);
  return `${base}/blobs/${encodeURIComponent(key)}?size=${size}&hash=${sha256}&expires=${expires}&sign=${sign}`;
}
export function downloadUrl(base: string, key: string) {
  const expires = Date.now() + URL_MS;
  return `${base}/blobs/${encodeURIComponent(key)}?expires=${expires}&sign=${signature("get", key, expires)}`;
}

/** The room an account uses, saves and images together. */
export async function usedBytes(userId: string): Promise<number> {
  let total = 0;
  for (const kind of FILE_KINDS) {
    const dir = join(root, kind, userId);
    for (const name of await readdir(dir).catch(() => [] as string[])) {
      total += (await stat(join(dir, name)).catch(() => null))?.size ?? 0;
    }
  }
  return total;
}
export async function assertRoom(userId: string, more: number) {
  if ((await usedBytes(userId)) + more > config.quotaBytes) throw new ApiError(413, "storage/quota-reached");
}

const publicPrefix = (base: string) => `${base}/images/`;
/** Images are stored as `file:<key>`, so the server's address may change. */
export function publicImage(base: string, stored: string | null | undefined): string | null {
  if (!stored) return null;
  return stored.startsWith("file:") ? publicPrefix(base) + stored.slice("file:images/".length) : stored;
}
/** What to store for a URL a client sends back: one of its own images, or a web image. */
export function storedImage(userId: string, url: unknown): string | null {
  if (url === null || url === "") return null;
  if (typeof url !== "string" || url.length > 2000) throw new ApiError(400, "image/bad-url");
  const own = /\/images\/([A-Za-z0-9]{8})\/([a-f0-9]{32}\.[a-z]+)$/.exec(url);
  if (own) {
    if (own[1] !== userId || !fileExists(`images/${own[1]}/${own[2]}`)) throw new ApiError(400, "image/not-uploaded");
    return `file:images/${own[1]}/${own[2]}`;
  }
  if (!/^https:\/\//.test(url)) throw new ApiError(400, "image/bad-url");
  return url;
}

/** Reserves a public image: where to PUT it, and the URL it will have. */
export async function reserveImage(ctx: Ctx, userId: string, ext: unknown, length: unknown, max: number) {
  const extension = `.${String(ext ?? "").toLowerCase().replace(/^\./, "")}`;
  if (!TYPES[extension]) throw new ApiError(400, "image/unsupported-type");
  if (typeof length !== "number" || !Number.isInteger(length) || length <= 0 || length > max) {
    throw new ApiError(413, "image/too-large");
  }
  await assertRoom(userId, length);
  const name = `${userId}/${longId()}${extension}`;
  return { presignedUrl: uploadUrl(ctx.base, `images/${name}`, length), url: publicPrefix(ctx.base) + name };
}

/** Keeps `bytes` in the account's private folder. */
export async function storeFile(userId: string, bytes: Uint8Array) {
  await assertRoom(userId, bytes.length);
  const key = `private/${userId}/${longId()}`;
  await mkdir(dirname(pathOf(key)), { recursive: true });
  await writeFile(pathOf(key), bytes, { mode: 0o600 });
  return key;
}
const DAY_MS = 24 * 60 * 60 * 1000;
/** Where a private file shows, under its name, for one to two days. The address
 * stays the same all day, so the app's image cache works. */
export function fileUrl(base: string, key: string, name: string, type: string) {
  const expires = (Math.floor(Date.now() / DAY_MS) + 2) * DAY_MS;
  const query = new URLSearchParams({ type, expires: String(expires), sign: signature("file", key, name, type, expires) });
  return `${base}/files/${encodeURIComponent(key)}/${encodeURIComponent(name)}?${query}`;
}

/** Writes a request's body to `target` once it is whole. */
export async function receive(ctx: Ctx, target: string, size: number, hash: string) {
  await mkdir(dirname(target), { recursive: true });
  const partial = `${target}.${longId()}.part`;
  const digest = createHash("sha256");
  let received = 0;
  const count = new Transform({
    transform(chunk, _encoding, done) {
      received += chunk.length;
      digest.update(chunk);
      done(received > size ? new ApiError(413, "file/too-large") : null, chunk);
    },
  });
  try {
    await pipeline(ctx.req, count, createWriteStream(partial, { mode: 0o600 }));
    if (received !== size) throw new ApiError(400, "file/incomplete");
    if (hash && digest.digest("hex") !== hash) throw new ApiError(400, "file/bad-checksum");
    await rename(partial, target);
  } catch (error) {
    await rm(partial, { force: true });
    throw error;
  }
}

async function send(ctx: Ctx, key: string, headers: Record<string, string>) {
  const info = await stat(pathOf(key)).catch(() => null);
  if (!info?.isFile()) throw new ApiError(404, "file/not-found");
  ctx.res.writeHead(200, { "Content-Length": info.size, "X-Content-Type-Options": "nosniff", ...headers });
  if (ctx.req.method === "HEAD") ctx.res.end();
  else await pipeline(createReadStream(pathOf(key)), ctx.res);
  return HANDLED;
}

function checkUrl(ctx: Ctx, expected: string) {
  if (!safeEqual(ctx.query.get("sign") ?? "", expected)) throw new ApiError(403, "file/bad-signature");
  if (!(Number(ctx.query.get("expires")) > Date.now())) throw new ApiError(403, "file/url-expired");
}

route("PUT", "/blobs/:key", async (ctx) => {
  const { key } = ctx.params as { key: string };
  const [size, hash, expires] = [Number(ctx.query.get("size")), ctx.query.get("hash") ?? "", Number(ctx.query.get("expires"))];
  checkUrl(ctx, signature("put", key, size, hash, expires));
  await receive(ctx, pathOf(key), size, hash);
  ctx.res.writeHead(200, { "Content-Length": 0 }).end();
  return HANDLED;
});
route("GET", "/blobs/:key", (ctx) => {
  const { key } = ctx.params as { key: string };
  checkUrl(ctx, signature("get", key, Number(ctx.query.get("expires"))));
  return send(ctx, key, { "Content-Type": "application/octet-stream" });
});
/** What a browser may show in place; anything else is only ever downloaded. */
const SHOWN = new Set([...Object.values(TYPES), "video/mp4", "video/webm", "audio/mpeg", "audio/ogg", "audio/mp4"]);
route("GET", "/files/:key/:name", (ctx) => {
  const { key, name } = ctx.params as { key: string; name: string };
  const type = ctx.query.get("type") ?? "";
  checkUrl(ctx, signature("file", key, name, type, Number(ctx.query.get("expires"))));
  const shown = SHOWN.has(type);
  return send(ctx, key, {
    "Content-Type": shown ? type : "application/octet-stream",
    "Content-Disposition": `${shown ? "inline" : "attachment"}; filename*=UTF-8''${encodeURIComponent(name).replace(/['()*]/g, (char) => `%${char.charCodeAt(0).toString(16)}`)}`,
    "Content-Security-Policy": "sandbox; default-src 'none'",
    "Cache-Control": "private, max-age=86400",
  });
});
const image = (ctx: Ctx) =>
  send(ctx, `images/${ctx.params.user}/${ctx.params.name}`, {
    "Content-Type": TYPES[extname(ctx.params.name!)] ?? "application/octet-stream",
    "Cache-Control": "public, max-age=31536000, immutable",
  });
route("GET", "/images/:user/:name", image);
route("HEAD", "/images/:user/:name", image);
