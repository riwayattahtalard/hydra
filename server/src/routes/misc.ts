// What the app also asks a server for: which features it has, its notes to
// users, the rules that find saves, and honest empty answers.

import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { pipeline } from "node:stream/promises";
import { createGzip } from "node:zlib";
import { requireUser } from "../auth.ts";
import { RULES_FILE, saveRules } from "../catalogue/saverules.ts";
import { catalogue, db } from "../db.ts";
import { assertRoom, uploadUrl } from "../files.ts";
import { findUser } from "../people.ts";
import type { StoredFile } from "../support.ts";
import { isEmpty } from "./move.ts";
import { ApiError, HANDLED, rateLimit, route, type Ctx } from "../http.ts";
import { longId, nowIso } from "../util.ts";

/** The app checks this before it uses a server, and keeps its local data per `id`. An `empty` one can take in another's accounts. */
route("GET", "/", () => ({ name: "marelle-server", version: "0.2.0", id: db.get("SELECT value FROM meta WHERE key = 'server-id'")!.value, empty: isEmpty() }));
route("GET", "/health", () => ({
  ok: db.get("SELECT 1 AS ok")!.ok === 1,
  steamGames: catalogue.get("SELECT COUNT(*) AS n FROM games WHERE shop = 'steam'")!.n,
  consoleGames: catalogue.get("SELECT COUNT(*) AS n FROM games WHERE shop = 'launchbox'")!.n,
}));
route("GET", "/features", () => [
  "RECOMPILATIONS", "RECOMPILATION_CLOUD_SAVES", "MULTIPART_HOSTER_DOWNLOADS", "CHECK_DOWNLOAD_WRITE_PERMISSION",
  "GLOBAL_LEADERBOARDS", "GAME_LEADERBOARDS_EXTENDED", "LEADERBOARD_BADGES", "LEADERBOARD_REPORTS", "SCREENSHOTS", "SCREENSHOT_COMMENTS", "CHAT_IMAGES"]);

const ATTACHMENTS: Record<string, string> = {
  "image/png": "png", "image/jpeg": "jpg", "image/webp": "webp", "image/gif": "gif", "video/mp4": "mp4", "video/webm": "webm", "video/quicktime": "mov",
};
const DAY_SECONDS = 24 * 60 * 60;
route("GET", "/profile/official-messages/unread", () => ({ unreadCount: 0, latestSeq: null, nextPollSeconds: DAY_SECONDS }));
route("GET", "/profile/official-messages", () => ({
  sender: { id: "HYDRAOFC", displayName: "Marelle", profileImageUrl: null }, messages: [], unreadCount: 0, hasMoreBefore: false, nextPollSeconds: DAY_SECONDS,
}));
route("POST", "/profile/official-messages/read", () => ({ unreadCount: 0 }));

route("GET", "/hosters/availability", () => ({ results: [] }));
route("POST", "/screenshots/telemetry", () => ({}));

/** A note for the inbox. */
export async function keepNote(ctx: Ctx, kind: string, files: StoredFile[] = []) {
  rateLimit(`note:${ctx.userId ?? ctx.ip}`, 10, 60 * 60_000);
  const body = JSON.stringify(await ctx.json());
  if (body.length > 60_000) throw new ApiError(413, "request/too-large");
  db.run("INSERT INTO feedback (id, user_id, kind, body, created_at, files) VALUES (?, ?, ?, ?, ?, ?)", longId(), ctx.userId, kind, body, nowIso(), JSON.stringify(files));
  return {};
}
const MB = 1024 * 1024;
route("POST", "/feedback", async (ctx) => {
  const body = await ctx.json();
  const { userId } = ctx;
  const files: StoredFile[] = [];
  const reserve = async (name: string, type: string, size: unknown, max: number) => {
    if (!userId || typeof size !== "number" || !Number.isInteger(size) || size <= 0 || size > max) return null;
    const file = { key: `private/${userId}/${longId()}`, name, type, size };
    files.push(file);
    return { url: uploadUrl(ctx.base, file.key, size), headers: { "Content-Type": type } };
  };
  const logsUpload = await reserve("journaux.txt.gz", "application/gzip", body.logsSize, 10 * MB);
  const attachmentUploads = [];
  for (const [index, given] of (Array.isArray(body.attachments) ? body.attachments.slice(0, 5) : []).entries()) {
    const extension = ATTACHMENTS[String(given?.contentType)];
    const upload = extension ? await reserve(`piece-${index + 1}.${extension}`, given.contentType, given.size, extension === "mp4" || extension === "webm" || extension === "mov" ? 100 * MB : 10 * MB) : null;
    if (upload) attachmentUploads.push(upload);
  }
  if (userId) await assertRoom(userId, files.reduce((sum, file) => sum + file.size, 0));
  await keepNote(ctx, "feedback", files);
  return { logsUpload, attachmentUploads };
});
route("POST", "/users/:id/report", (ctx) => {
  requireUser(ctx);
  if (!findUser(ctx.params.id!)) throw new ApiError(404, "user/not-found");
  return keepNote(ctx, `report user ${ctx.params.id}`);
});
route("POST", "/profile/chats/:friend/messages/:seq/report", (ctx) => {
  requireUser(ctx);
  return keepNote(ctx, `report message ${ctx.params.seq} from ${ctx.params.friend}`);
});

// ---- the rules that find each game's saves

route("GET", "/games/:shop/:objectId/save-rules", (ctx) => {
  requireUser(ctx);
  const { shop, objectId } = ctx.params;
  if (shop !== "steam" || !/^\d{1,10}$/.test(objectId!)) throw new ApiError(404, "game/no-save-rules");
  const rules = saveRules(objectId!);
  if (!rules) throw new ApiError(503, "game/save-rules-unavailable");
  return rules;
});
route("GET", "/manifest.yaml", async (ctx) => {
  const file = RULES_FILE;
  const info = await stat(file).catch(() => null);
  if (!info) throw new ApiError(503, "game/save-rules-unavailable");
  const etag = `"${info.size.toString(36)}-${Math.trunc(info.mtimeMs).toString(36)}"`;
  const headers: Record<string, string> = { "Content-Type": "application/yaml; charset=utf-8", ETag: etag, "Last-Modified": info.mtime.toUTCString() };
  if (ctx.req.headers["if-none-match"] === etag) {
    ctx.res.writeHead(304, headers).end();
    return HANDLED;
  }
  const zip = /\bgzip\b/.test(String(ctx.req.headers["accept-encoding"] ?? ""));
  ctx.res.writeHead(200, zip ? { ...headers, "Content-Encoding": "gzip" } : { ...headers, "Content-Length": String(info.size) });
  if (zip) await pipeline(createReadStream(file), createGzip(), ctx.res);
  else await pipeline(createReadStream(file), ctx.res);
  return HANDLED;
});
