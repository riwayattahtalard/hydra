import { createHash, randomBytes, randomInt } from "node:crypto";

const ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";

/** An id of 8 letters and digits, the shape the app accepts for users and sources. */
export function shortId(length = 8): string {
  let out = "";
  for (let i = 0; i < length; i++) out += ALPHABET[randomInt(ALPHABET.length)];
  return out;
}

export const longId = () => randomBytes(16).toString("hex");
export const sha256 = (data: string | Buffer) => createHash("sha256").update(data).digest("hex");
export const nowIso = () => new Date().toISOString();
export const sleep = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

export function parseJson<T>(text: string | null | undefined, fallback: T): T {
  if (!text) return fallback;
  try {
    return JSON.parse(text) as T;
  } catch {
    return fallback;
  }
}

/** A title to compare: lowercase letters and digits, words kept apart. */
export function normalizeTitle(title: string): string {
  const flipped = title.replace(/^(.*?), (the|a|an|le|la|les)\b/i, "$2 $1");
  return flipped
    // Before NFKD, which writes ™ as the letters TM
    .replace(/[™®©]/g, " ")
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/&/g, " and ")
    .replace(/['’`]/g, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim()
    .replace(/^the /, "");
}

export const log = (message: string) => console.log(`${nowIso()} ${message}`);
export const logError = (message: string, error: unknown) =>
  console.error(`${nowIso()} ${message}: ${describeError(error)}`);
/** With its cause: "fetch failed" alone says nothing. */
function describeError(error: unknown): string {
  if (!(error instanceof Error)) return String(error);
  const cause = error.cause as { code?: string; message?: string } | undefined;
  return cause ? `${error.message} (${cause.code ?? cause.message})` : error.message;
}
