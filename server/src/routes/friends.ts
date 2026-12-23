import { requireUser } from "../auth.ts";
import { giveBadges } from "../badges.ts";
import { db, type Row } from "../db.ts";
import { assertRoom, uploadUrl } from "../files.ts";
import { ApiError, rateLimit, route, skip, take, type Ctx } from "../http.ts";
import { areFriends, card, findUser, friendIds, friendship, hasBlocked } from "../people.ts";
import { PICTURE_TYPES, pictureUrl, readPicture, sizeOf } from "../pictures.ts";
import { isOnline, publish } from "../realtime.ts";
import { longId, nowIso } from "../util.ts";
import { notify } from "./notifications.ts";
import { friendCards } from "./profile.ts";

route("GET", "/profile/friends", (ctx) => {
  const userId = requireUser(ctx);
  const ids = friendIds(userId);
  const online = ids.filter(isOnline);
  const sorted = [...online, ...ids.filter((id) => !isOnline(id))];
  return { totalFriends: ids.length, onlineFriends: online.length, friends: friendCards(ctx, userId, sorted.slice(skip(ctx), skip(ctx) + take(ctx, 12, 200))) };
});
route("GET", "/profile/friends/search", (ctx) => {
  const userId = requireUser(ctx);
  const query = (ctx.query.get("query") ?? "").trim().toLowerCase();
  const found = friendIds(userId).filter((id) => String(findUser(id)!.display_name).toLowerCase().includes(query));
  return { friends: friendCards(ctx, userId, found.slice(skip(ctx), skip(ctx) + take(ctx, 12, 200))) };
});

// ---- requests

const REQUESTS = "/profile/friend-requests";
route("GET", REQUESTS, (ctx) => {
  const userId = requireUser(ctx);
  return db
    .all("SELECT a, u.* FROM friendships f JOIN users u ON u.id = CASE WHEN f.a = ? THEN f.b ELSE f.a END WHERE f.status = 'PENDING' AND (f.a = ? OR f.b = ?) ORDER BY f.created_at DESC", userId, userId, userId)
    .map((row) => ({ ...card(ctx.base, row), type: row.a === userId ? "SENT" : "RECEIVED" }));
});
function accept(sender: string, receiver: string) {
  db.run("UPDATE friendships SET status = 'ACCEPTED' WHERE a = ? AND b = ?", sender, receiver);
  const user = findUser(receiver)!;
  notify(sender, "FRIEND_REQUEST_ACCEPTED", { accepterDisplayName: user.display_name, accepterId: receiver }, user.profile_image, `/profile/${receiver}`);
  publish(sender, "friendPresence", { friendId: receiver, isOnline: isOnline(receiver) });
  publish(receiver, "friendPresence", { friendId: sender, isOnline: isOnline(sender) });
  for (const id of [sender, receiver]) giveBadges(id);
}
route("POST", REQUESTS, async (ctx) => {
  const userId = requireUser(ctx);
  rateLimit(`friend:${userId}`, 30, 60 * 60_000);
  const code = String((await ctx.json()).friendCode ?? "").trim();
  // The app gives the 8-character code; a username works too
  const friend = findUser(code) ?? db.get("SELECT * FROM users WHERE username = ?", code);
  if (!friend || friend.id === userId || hasBlocked(friend.id, userId)) throw new ApiError(404, "user/not-found");
  const known = friendship(userId, friend.id);
  if (known?.status === "ACCEPTED") throw new ApiError(409, "friend-request/already-friends");
  if (known?.a === userId) throw new ApiError(409, "friend-request/already-sent");
  if (known) {
    accept(friend.id, userId);
    return {};
  }
  db.run("DELETE FROM blocks WHERE user_id = ? AND blocked_id = ?", userId, friend.id);
  db.run("INSERT INTO friendships VALUES (?, ?, 'PENDING', ?)", userId, friend.id, Date.now());
  const me = findUser(userId)!;
  notify(friend.id, "FRIEND_REQUEST_RECEIVED", { senderDisplayName: me.display_name, senderId: userId }, me.profile_image, `/profile/${userId}`);
  publish(friend.id, "friendRequest", { senderId: userId });
  return {};
});
route("PATCH", `${REQUESTS}/:id`, async (ctx) => {
  const userId = requireUser(ctx);
  const { requestState } = await ctx.json();
  const request = db.get("SELECT * FROM friendships WHERE a = ? AND b = ? AND status = 'PENDING'", ctx.params.id, userId);
  if (!request) throw new ApiError(404, "friend-request/not-found");
  if (requestState === "ACCEPTED") accept(request.a, userId);
  else if (requestState === "REFUSED") db.run("DELETE FROM friendships WHERE a = ? AND b = ?", request.a, userId);
  else throw new ApiError(400, "friend-request/bad-state");
  return {};
});
/** Takes back a request, refuses one, or ends a friendship. */
const undo = (ctx: Ctx) => {
  const userId = requireUser(ctx);
  const { changes } = db.run("DELETE FROM friendships WHERE (a = ? AND b = ?) OR (a = ? AND b = ?)", userId, ctx.params.id, ctx.params.id, userId);
  if (!changes) throw new ApiError(404, "friend-request/not-found");
  return {};
};
route("DELETE", `${REQUESTS}/:id`, undo);
route("DELETE", "/profile/friends/:id", undo);

// ---- chat between friends

const CHATS = "/profile/chats";
const chatOf = (a: string, b: string) => [a, b].sort().join(":");
const canSend = (userId: string, friendId: string) => areFriends(userId, friendId) && !hasBlocked(userId, friendId) && !hasBlocked(friendId, userId);

/** The other person of a chat: a friend, or somebody a chat exists with. */
function partner(ctx: Ctx) {
  const userId = requireUser(ctx);
  const friend = findUser(ctx.params.friend!);
  if (!friend) throw new ApiError(404, "user/not-found");
  const chat = chatOf(userId, friend.id);
  if (!areFriends(userId, friend.id) && !db.get("SELECT 1 FROM messages WHERE chat = ? LIMIT 1", chat)) throw new ApiError(403, "chat/not-friends");
  return { userId, friend, chat };
}
const readSeq = (chat: string, userId: string) => (db.get("SELECT seq FROM chat_reads WHERE chat = ? AND user_id = ?", chat, userId)?.seq ?? 0) as number;
const unread = (chat: string, userId: string) =>
  db.get("SELECT COUNT(*) AS n FROM messages WHERE chat = ? AND sender_id <> ? AND seq > ?", chat, userId, readSeq(chat, userId))!.n as number;
const reactionsOf = (chat: string, seq: number) =>
  db.all("SELECT user_id, emoji, updated_at FROM reactions WHERE chat = ? AND seq = ?", chat, seq).map((row) => ({ userId: row.user_id, emoji: row.emoji, updatedAt: row.updated_at }));

const filesOf = (chat: string, seq: number) => db.all("SELECT * FROM chat_files WHERE chat = ? AND seq = ? ORDER BY position", chat, seq);
const fileCount = (chat: string, seq: number) => db.get("SELECT COUNT(*) AS n FROM chat_files WHERE chat = ? AND seq = ?", chat, seq)!.n as number;

function message(base: string, row: Row) {
  const reply = row.reply_to ? db.get("SELECT sender_id, body FROM messages WHERE chat = ? AND seq = ?", row.chat, row.reply_to) : undefined;
  return {
    seq: row.seq, senderId: row.sender_id, body: row.body, hidden: false, clientNonce: row.nonce, createdAt: row.created_at,
    replyToSeq: row.reply_to, replyTo: reply ? { senderId: reply.sender_id, body: reply.body, hidden: false, attachmentCount: fileCount(row.chat, row.reply_to) } : null,
    reactions: reactionsOf(row.chat, row.seq),
    attachments: filesOf(row.chat, row.seq).map((file) => ({
      id: file.id, contentType: file.type, width: file.width, height: file.height, spoiler: file.spoiler === 1, url: pictureUrl(base, file.file, file.type),
    })),
  };
}

/** Everyone the user has written with, the latest first. */
const conversations = (userId: string) =>
  db.all(
    `SELECT m.* FROM messages m JOIN (SELECT chat, MAX(seq) AS seq FROM messages WHERE chat LIKE ? OR chat LIKE ? GROUP BY chat) last
     ON last.chat = m.chat AND last.seq = m.seq ORDER BY m.created_at DESC`,
    `${userId}:%`, `%:${userId}`,
  ).filter((row) => row.chat.split(":").includes(userId))
    .map((row) => ({ row, friendId: row.chat.split(":").find((id: string) => id !== userId) as string }))
    .filter(({ friendId }) => findUser(friendId));

route("GET", CHATS, (ctx) => {
  const userId = requireUser(ctx);
  const all = conversations(userId);
  const from = Math.max(0, Number(ctx.query.get("cursor")) || 0);
  const size = take(ctx, 20, 100);
  return {
    conversations: all.slice(from, from + size).map(({ row, friendId }) => ({
      friendId, friend: card(ctx.base, findUser(friendId)!),
      lastMessage: { senderId: row.sender_id, body: row.body, hidden: false, attachmentCount: fileCount(row.chat, row.seq), seq: row.seq, createdAt: row.created_at },
      lastMessageAt: row.created_at, lastReadSeq: readSeq(row.chat, userId), unreadCount: unread(row.chat, userId), canSend: canSend(userId, friendId),
    })),
    nextCursor: from + size < all.length ? String(from + size) : null,
  };
});
route("GET", `${CHATS}/unread`, (ctx) => {
  const userId = requireUser(ctx);
  const list = conversations(userId)
    .map(({ row, friendId }) => ({ friendId, unreadCount: unread(row.chat, userId), lastMessageAt: row.created_at }))
    .filter((entry) => entry.unreadCount > 0);
  return { totalUnread: list.reduce((sum, entry) => sum + entry.unreadCount, 0), conversations: list };
});
route("GET", `${CHATS}/:friend/messages`, (ctx) => {
  const { userId, friend, chat } = partner(ctx);
  const size = take(ctx, 50, 200);
  const after = ctx.query.get("after");
  const before = Number(ctx.query.get("before")) || Number.MAX_SAFE_INTEGER;
  const rows = after !== null
    ? db.all("SELECT * FROM messages WHERE chat = ? AND seq > ? ORDER BY seq LIMIT ?", chat, Number(after) || 0, size + 1)
    : db.all("SELECT * FROM messages WHERE chat = ? AND seq < ? ORDER BY seq DESC LIMIT ?", chat, before, size + 1);
  const page = rows.slice(0, size);
  if (after === null) page.reverse();
  return {
    messages: page.map((row) => message(ctx.base, row)), hasMore: rows.length > size, canSend: canSend(userId, friend.id), lastReadSeq: readSeq(chat, userId),
    unreadCount: unread(chat, userId), pendingMessages: [],
  };
});
const MB = 1024 * 1024;
const MAX_FILES = 4;
const maxSize = (type: string) => (type === "image/gif" ? 8 : 2) * MB;
route("POST", `${CHATS}/:friend/attachments`, async (ctx) => {
  const { userId, friend, chat } = partner(ctx);
  if (!canSend(userId, friend.id)) throw new ApiError(403, "chat/not-friends");
  const body = await ctx.json();
  if (!PICTURE_TYPES.includes(body.contentType)) throw new ApiError(400, "chat/bad-attachment");
  const size = sizeOf(body.size, maxSize(body.contentType), "chat/attachment-too-large");
  rateLimit(`chat-file:${userId}`, 60, 10 * 60_000);
  await assertRoom(userId, size);
  const id = longId();
  const file = `private/${userId}/${longId()}`;
  db.run("INSERT INTO chat_files (id, user_id, chat, file, type, size, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)", id, userId, chat, file, body.contentType, size, Date.now());
  return { id, uploadUrl: uploadUrl(ctx.base, file, size), expiresAt: new Date(Date.now() + 60 * 60_000).toISOString() };
});
/** The pictures a message names: the sender's own, for this chat, and really sent. */
async function attached(userId: string, chat: string, given: unknown) {
  if (given === undefined || given === null) return [];
  if (!Array.isArray(given) || given.length > MAX_FILES) throw new ApiError(400, "chat/bad-message");
  const found: { id: string; type: string; width: number; height: number; spoiler: number }[] = [];
  for (const entry of given) {
    const row = db.get("SELECT * FROM chat_files WHERE id = ? AND user_id = ? AND chat = ? AND seq IS NULL", String(entry?.id ?? ""), userId, chat);
    const picture = row && (await readPicture(row.file));
    if (!row || !picture || found.some((other) => other.id === row.id)) throw new ApiError(404, "chat/attachment-not-found");
    found.push({ ...picture, id: row.id as string, spoiler: entry.spoiler === true ? 1 : 0 });
  }
  return found;
}
route("POST", `${CHATS}/:friend/messages`, async (ctx) => {
  const { userId, friend, chat } = partner(ctx);
  const body = await ctx.json();
  const text = typeof body.body === "string" ? body.body.trim() : "";
  const nonce = String(body.clientNonce ?? "").slice(0, 100);
  if ((!text && !body.attachments?.length) || text.length > 4000 || !nonce) throw new ApiError(400, "chat/bad-message");
  if (!canSend(userId, friend.id)) throw new ApiError(403, "chat/not-friends");
  const sent = () => db.get("SELECT * FROM messages WHERE chat = ? AND sender_id = ? AND nonce = ?", chat, userId, nonce);
  const before = sent();
  if (before) return message(ctx.base, before);
  const files = await attached(userId, chat, body.attachments);
  // The same message, sent again meanwhile
  const meanwhile = sent();
  if (meanwhile) return message(ctx.base, meanwhile);
  try {
    rateLimit(`chat:${userId}`, 30, 30_000);
  } catch {
    throw new ApiError(429, "chat/rate-limited");
  }
  const reply = Number.isInteger(body.replyToSeq) && db.get("SELECT 1 FROM messages WHERE chat = ? AND seq = ?", chat, body.replyToSeq) ? body.replyToSeq : null;
  const row = db.tx(() => {
    const added = db.get(
      "INSERT INTO messages VALUES (?, (SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE chat = ?), ?, ?, ?, ?, ?) RETURNING *",
      chat, chat, userId, text, nonce, reply, nowIso(),
    )!;
    files.forEach((file, position) => db.run(
      "UPDATE chat_files SET seq = ?, position = ?, type = ?, width = ?, height = ?, spoiler = ? WHERE id = ?",
      added.seq, position, file.type, file.width, file.height, file.spoiler, file.id,
    ));
    return added;
  });
  const out = message(ctx.base, row);
  for (const id of [friend.id, userId]) publish(id, "chatMessage", { ...out, recipientId: friend.id });
  return out;
});
route("GET", `${CHATS}/:friend/pending/:nonce`, (ctx) => {
  const { userId, chat } = partner(ctx);
  const row = db.get("SELECT * FROM messages WHERE chat = ? AND sender_id = ? AND nonce = ?", chat, userId, ctx.params.nonce);
  if (!row) throw new ApiError(404, "chat/message-not-found");
  return message(ctx.base, row);
});
route("POST", `${CHATS}/:friend/typing`, (ctx) => {
  const { userId, friend } = partner(ctx);
  if (canSend(userId, friend.id)) publish(friend.id, "chatTyping", { senderId: userId });
  return {};
});
route("POST", `${CHATS}/:friend/read`, async (ctx) => {
  const { userId, chat } = partner(ctx);
  const last = db.get("SELECT COALESCE(MAX(seq), 0) AS seq FROM messages WHERE chat = ?", chat)!.seq as number;
  const body = await ctx.json();
  const seq = Math.min(last, Math.max(0, Math.trunc(Number(body.seq ?? body.upToSeq) || 0)));
  db.run("INSERT INTO chat_reads VALUES (?, ?, ?) ON CONFLICT DO UPDATE SET seq = MAX(seq, excluded.seq)", chat, userId, seq);
  return { unreadCount: unread(chat, userId) };
});
async function react(ctx: Ctx, emoji: string | null) {
  const { userId, friend, chat } = partner(ctx);
  const seq = Number(ctx.params.seq);
  if (!db.get("SELECT 1 FROM messages WHERE chat = ? AND seq = ?", chat, seq)) throw new ApiError(404, "chat/message-not-found");
  if (!canSend(userId, friend.id)) throw new ApiError(403, "chat/not-friends");
  const now = nowIso();
  if (emoji) db.run("INSERT OR REPLACE INTO reactions VALUES (?, ?, ?, ?, ?)", chat, seq, userId, emoji, now);
  else db.run("DELETE FROM reactions WHERE chat = ? AND seq = ? AND user_id = ?", chat, seq, userId);
  for (const id of [friend.id, userId]) publish(id, "chatReaction", { senderId: userId, recipientId: friend.id, seq, emoji, updatedAt: now });
  return { seq, reactions: reactionsOf(chat, seq) };
}
route("PUT", `${CHATS}/:friend/messages/:seq/reaction`, async (ctx) => {
  const { emoji } = await ctx.json();
  if (typeof emoji !== "string" || !emoji || emoji.length > 32 || /[<>\s]/.test(emoji)) throw new ApiError(400, "chat/bad-reaction");
  return react(ctx, emoji);
});
route("DELETE", `${CHATS}/:friend/messages/:seq/reaction`, (ctx) => react(ctx, null));
