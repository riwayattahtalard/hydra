// Our own support: one conversation per account, answered from the inbox
// (`routes/inbox.ts`). The app talks to it as to a Chatwoot website inbox
// (`routes/support.ts`), so its chat window works as it is.

import type { WebSocket } from "ws";
import { safeEqual, signature } from "./auth.ts";
import { db, type Row } from "./db.ts";
import { fileUrl, publicImage } from "./files.ts";
import { findUser } from "./people.ts";
import { notify } from "./routes/notifications.ts";
import { parseJson } from "./util.ts";

export const USER = 0;
export const TEAM = 1;
export const TEMPLATE = 3;
export interface StoredFile { key: string; name: string; type: string; size: number }

const seconds = () => Math.floor(Date.now() / 1000);

export const isAdmin = (userId: string) => db.get("SELECT 1 FROM admins WHERE user_id = ?", userId) !== undefined;
export const admins = () => db.all("SELECT u.* FROM admins a JOIN users u ON u.id = a.user_id ORDER BY u.created_at");

// ---- signed tokens. A new password makes them all useless.

const sign = (use: string, userId: string, expires: number) =>
  signature(use, userId, expires, findUser(userId)?.password ?? "");
export type TokenUse = "support" | "support-room" | "inbox" | "steam-link";
export function makeToken(use: TokenUse, userId: string, days: number) {
  const expires = days ? Math.round(Date.now() + days * 24 * 60 * 60 * 1000) : 0;
  return `${userId}.${expires}.${sign(use, userId, expires)}`;
}
/** The token's account, or null. */
export function openToken(use: TokenUse, token: string): string | null {
  const [userId = "", expires = "", given = ""] = token.split(".");
  if (!findUser(userId) || !safeEqual(given, sign(use, userId, Number(expires)))) return null;
  return expires === "0" || Number(expires) > Date.now() ? userId : null;
}

// ---- conversations

export const threadOf = (userId: string) => db.get("SELECT * FROM support_threads WHERE user_id = ?", userId);
export function ensureThread(userId: string): Row {
  db.run("INSERT OR IGNORE INTO support_threads (user_id) VALUES (?)", userId);
  return threadOf(userId)!;
}
export const hasMessages = (thread: Row | undefined) =>
  thread !== undefined && db.get("SELECT 1 FROM support_messages WHERE thread_id = ? LIMIT 1", thread.id) !== undefined;

export const conversation = (thread: Row) => ({ id: thread.id, inbox_id: 1, status: thread.status, contact_last_seen_at: thread.user_seen_at });

export function agents() {
  return admins().map((user, index) => ({ id: index + 1, userId: user.id as string, name: user.display_name as string, picture: user.profile_image as string | null }));
}

/** A message as Chatwoot's widget gives it. */
export function message(base: string, row: Row) {
  const author = row.type === TEAM && row.author_id ? findUser(row.author_id) : undefined;
  return {
    id: row.id, conversation_id: row.thread_id, message_type: row.type, created_at: row.created_at, private: false,
    content: row.content, content_type: row.content_type, content_attributes: parseJson(row.attributes, {}),
    attachments: parseJson<StoredFile[]>(row.files, []).map((file, index) => ({
      id: row.id * 100 + index, message_id: row.id, file_size: file.size, content_type: file.type,
      file_type: /^(image|video|audio)\//.exec(file.type)?.[1] ?? "file", data_url: fileUrl(base, file.key, file.name, file.type),
    })),
    ...(author ? { sender: { name: author.display_name, available_name: author.display_name, avatar_url: publicImage(base, author.profile_image) ?? "" } } : {}),
  };
}

export function addMessage(base: string, thread: Row, input: { type: number; authorId?: string; content: string; contentType?: string; attributes?: object; files?: StoredFile[] }) {
  const row = db.get(
    "INSERT INTO support_messages (thread_id, type, author_id, content, content_type, attributes, files, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING *",
    thread.id, input.type, input.authorId ?? null, input.content, input.contentType ?? "text", JSON.stringify(input.attributes ?? {}), JSON.stringify(input.files ?? []), seconds(),
  )!;
  const out = message(base, row);
  tellRoom(thread.user_id, "message.created", out);
  if (input.type !== TEMPLATE && thread.status !== "open") setStatus(base, thread, "open");
  if (input.type === USER) {
    db.run("UPDATE support_threads SET user_seen_at = ? WHERE id = ?", row.created_at, thread.id);
    tellTeam(thread, row);
  } else if (input.type === TEAM) {
    db.run("UPDATE support_threads SET team_seen_id = MAX(team_seen_id, ?) WHERE id = ?", row.id, thread.id);
  }
  return out;
}

/** One notification per admin until the message is read, not one per message. */
function tellTeam(thread: Row, row: Row) {
  const before = db.get("SELECT 1 FROM support_messages WHERE thread_id = ? AND type = 0 AND id > ? AND id < ? LIMIT 1", thread.id, thread.team_seen_id, row.id);
  const user = findUser(thread.user_id)!;
  if (before) return;
  for (const admin of admins()) if (admin.id !== user.id) notify(admin.id, "SUPPORT_MESSAGE", { displayName: user.display_name }, user.profile_image, "/settings?tab=general");
}

export function setStatus(base: string, thread: Row, status: "open" | "resolved") {
  db.run("UPDATE support_threads SET status = ? WHERE id = ?", status, thread.id);
  const now = { ...thread, status };
  tellRoom(thread.user_id, "conversation.status_changed", conversation(now));
  if (status === "resolved" && thread.status !== "resolved") {
    const asked = db.get("SELECT content_type, attributes FROM support_messages WHERE thread_id = ? ORDER BY id DESC LIMIT 1", thread.id);
    // The app asks for a rating; once per problem
    if (asked && asked.content_type !== "input_csat") addMessage(base, now, { type: TEMPLATE, content: "", contentType: "input_csat", attributes: { display_type: "emoji" } });
  }
}

// ---- who is there

const TYPING_MS = 30_000;
const typing = new Map<string, number>();
export function userTyping(userId: string, on: boolean) {
  if (on) typing.set(userId, Date.now());
  else typing.delete(userId);
}
export const isTyping = (userId: string) => Date.now() - (typing.get(userId) ?? 0) < TYPING_MS;

const TEAM_MS = 90_000;
const teamSeen = new Map<string, number>();
export const teamOnline = (userId: string) => Date.now() - (teamSeen.get(userId) ?? 0) < TEAM_MS;
const presence = () => ({ users: Object.fromEntries(agents().filter((agent) => teamOnline(agent.userId)).map((agent) => [agent.id, "online"])) });
export function teamHere(userId: string) {
  const known = teamOnline(userId);
  teamSeen.set(userId, Date.now());
  if (!known) tellEveryone("presence.update", presence());
}
let wasOnline = false;
setInterval(() => {
  const online = [...teamSeen.keys()].some(teamOnline);
  if (wasOnline && !online) tellEveryone("presence.update", presence());
  wasOnline = online;
  for (const [userId, at] of typing) if (Date.now() - at > TYPING_MS) typing.delete(userId);
}, 15_000).unref();

// ---- the live connection: Rails' ActionCable, as the app speaks it

const rooms = new Map<string, Map<WebSocket, string>>();
const PING_MS = 3000;

export function tellRoom(userId: string, event: string, data: object) {
  for (const [socket, identifier] of rooms.get(userId) ?? []) {
    if (socket.readyState === socket.OPEN) socket.send(JSON.stringify({ identifier, message: { event, data } }));
  }
}
function tellEveryone(event: string, data: object) {
  for (const userId of rooms.keys()) tellRoom(userId, event, data);
}

export function cable(socket: WebSocket) {
  const send = (frame: object) => socket.readyState === socket.OPEN && socket.send(JSON.stringify(frame));
  let userId: string | null = null;
  let heardAt = Date.now();
  const ping = setInterval(() => {
    // The app speaks every minute; one that never subscribed gets 10 seconds
    if (Date.now() - heardAt > (userId ? 3 * 60_000 : 10_000)) socket.terminate();
    else send({ type: "ping", message: seconds() });
  }, PING_MS);
  socket.on("message", (data) => {
    const frame = parseJson<Row>(String(data), {});
    if (frame.command !== "subscribe") {
      if (userId) heardAt = Date.now();
      return;
    }
    const identifier = String(frame.identifier ?? "");
    const owner = openToken("support-room", String(parseJson<Row>(identifier, {}).pubsub_token ?? ""));
    if (!owner || (userId && userId !== owner)) return send({ identifier, type: "reject_subscription" });
    userId = owner;
    heardAt = Date.now();
    const room = rooms.get(owner) ?? new Map<WebSocket, string>();
    room.set(socket, identifier);
    rooms.set(owner, room);
    send({ identifier, type: "confirm_subscription" });
    send({ identifier, message: { event: "presence.update", data: presence() } });
  });
  socket.on("error", () => socket.terminate());
  socket.on("close", () => {
    clearInterval(ping);
    const room = userId ? rooms.get(userId) : undefined;
    room?.delete(socket);
    if (userId && room?.size === 0) rooms.delete(userId);
  });
  send({ type: "welcome" });
}
