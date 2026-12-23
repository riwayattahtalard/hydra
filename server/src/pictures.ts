// Pictures that follow somebody's privacy: they live in the account's private
// folder and show through signed addresses, unlike profile images.

import { open } from "node:fs/promises";
import { fileUrl, pathOf } from "./files.ts";
import { ApiError } from "./http.ts";
import { areFriends } from "./people.ts";

export const PICTURE_TYPES = ["image/jpeg", "image/png", "image/gif"];
export const VISIBILITIES = ["PUBLIC", "FRIENDS", "PRIVATE"];

/** Whether `viewer` may see what `owner` set to `visibility`. */
export function maySee(viewer: string | null, owner: string, visibility: string) {
  if (viewer === owner || visibility === "PUBLIC") return true;
  return visibility === "FRIENDS" && viewer !== null && areFriends(viewer, owner);
}
export function visibilityOf(value: unknown, code: string, allowed = VISIBILITIES): string {
  if (!allowed.includes(value as string)) throw new ApiError(400, code);
  return value as string;
}
/** An upload's announced size, which its address is signed for. */
export function sizeOf(value: unknown, max: number, code: string): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value <= 0) throw new ApiError(400, code);
  if (value > max) throw new ApiError(413, code);
  return value;
}
export const pictureUrl = (base: string, key: string, type = "image/jpeg") => fileUrl(base, key, `image.${type.split("/")[1]}`, type);

/** What a file really is, from its first bytes: its type and size in pixels.
 * Null when it isn't a picture the app can show. */
export async function readPicture(key: string): Promise<{ type: string; width: number; height: number } | null> {
  const file = await open(pathOf(key)).catch(() => null);
  if (!file) return null;
  try {
    const head = Buffer.alloc(256 * 1024);
    const { bytesRead } = await file.read(head, 0, head.length, 0);
    return measure(head.subarray(0, bytesRead));
  } finally {
    await file.close();
  }
}

export function measure(bytes: Buffer): { type: string; width: number; height: number } | null {
  if (bytes.length >= 24 && bytes.readUInt32BE(0) === 0x89504e47 && bytes.toString("latin1", 12, 16) === "IHDR") {
    return { type: "image/png", width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
  }
  if (bytes.length >= 10 && /^GIF8[79]a$/.test(bytes.toString("latin1", 0, 6))) {
    return { type: "image/gif", width: bytes.readUInt16LE(6), height: bytes.readUInt16LE(8) };
  }
  if (bytes.length < 4 || bytes.readUInt16BE(0) !== 0xffd8) return null;
  for (let at = 2; at + 9 < bytes.length;) {
    if (bytes[at] !== 0xff) return null;
    const marker = bytes[at + 1]!;
    if (marker === 0xff) at += 1;
    // The frame header: every SOF marker but the tables that share their range
    else if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      return { type: "image/jpeg", width: bytes.readUInt16BE(at + 7), height: bytes.readUInt16BE(at + 5) };
    } else at += 2 + bytes.readUInt16BE(at + 2);
  }
  return null;
}
