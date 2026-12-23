// Forms with files, as browsers and the app send them.

import { storeFile } from "./files.ts";
import { ApiError, readBody, type Ctx } from "./http.ts";
import type { StoredFile } from "./support.ts";

const MB = 1024 * 1024;
const FILE_MAX = 40 * MB;
// All of it is held in memory: a Raspberry Pi has little
const FORM_MAX = 80 * MB;

export async function readForm(ctx: Ctx): Promise<FormData> {
  const type = String(ctx.req.headers["content-type"] ?? "");
  const bytes = await readBody(ctx.req, type.startsWith("multipart/") ? FORM_MAX : MB);
  try {
    return await new Response(new Uint8Array(bytes), { headers: { "Content-Type": type } }).formData();
  } catch {
    throw new ApiError(400, "request/bad-form");
  }
}

/** Stores a form's files in the account's private folder. */
export async function storeFormFiles(userId: string, form: FormData, field: string): Promise<StoredFile[]> {
  const files = form.getAll(field).filter((value): value is File => typeof value !== "string" && value.size > 0);
  if (files.length > 10) throw new ApiError(413, "file/too-many");
  if (files.some((file) => file.size > FILE_MAX)) throw new ApiError(413, "file/too-large");
  const stored: StoredFile[] = [];
  for (const file of files) {
    const name = file.name.replace(/[\u0000-\u001f/\\]/g, "_").slice(-150) || "file";
    const type = /^[a-z]+\/[a-z0-9.+-]+$/.test(file.type) ? file.type : "application/octet-stream";
    stored.push({ key: await storeFile(userId, new Uint8Array(await file.arrayBuffer())), name, type, size: file.size });
  }
  return stored;
}
