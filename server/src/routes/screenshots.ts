// Shared screenshots: the upload in three steps, the walls of a profile and of
// a game, likes, comments and their votes.

import { requireUser } from "../auth.ts";
import { giveBadges } from "../badges.ts";
import { db, type Row } from "../db.ts";
import { assertRoom, fileExists, removeFile, uploadUrl } from "../files.ts";
import { ApiError, rateLimit, route, take, type Ctx } from "../http.ts";
import { ensureGame, ensureGames, gameAssets } from "../library.ts";
import { canSeeProfile, card, findUser, hasBlocked, visibleUser } from "../people.ts";
import { maySee, pictureUrl, readPicture, sizeOf, visibilityOf } from "../pictures.ts";
import { longId, parseJson } from "../util.ts";
import { plainText, sanitizeHtml } from "./html.ts";
import { keepNote } from "./misc.ts";
import { notify } from "./notifications.ts";

const MB = 1024 * 1024;
export const COMMENT_POLICIES = ["EVERYONE", "FRIENDS", "NOBODY"];
const settingsOf = (user: Row) => parseJson<Row>(user.settings, {});
export const screenshotSettings = (user: Row) => {
  const settings = settingsOf(user);
  return {
    screenshotsVisibility: (settings.screenshotsVisibility ?? "PUBLIC") as string,
    screenshotCommentsPolicy: (settings.screenshotCommentsPolicy ?? "EVERYONE") as string,
  };
};

const COUNTS = `
  (SELECT COUNT(*) FROM screenshot_likes WHERE screenshot_id = s.id) AS likes,
  (SELECT COUNT(*) FROM screenshot_comments WHERE screenshot_id = s.id) AS comments`;
/** Hidden games stay hidden, their screenshots too. */
const HIDDEN = "EXISTS (SELECT 1 FROM library l WHERE l.user_id = s.user_id AND l.shop = s.shop AND l.object_id = s.object_id AND (l.hidden OR l.concealed))";

const missing = () => new ApiError(404, "screenshots/not-found");

function mayComment(viewer: string | null, row: Row, owner: Row) {
  if (!viewer || !row.comments_enabled) return false;
  if (viewer === owner.id) return true;
  const { screenshotCommentsPolicy } = screenshotSettings(owner);
  return maySee(viewer, owner.id, { EVERYONE: "PUBLIC", FRIENDS: "FRIENDS" }[screenshotCommentsPolicy] ?? "PRIVATE");
}

function view(ctx: Ctx, row: Row) {
  const owner = findUser(row.user_id)!;
  const custom = row.shop === "custom";
  const assets = custom || !row.object_id ? null : gameAssets(row.shop, row.object_id, row.title);
  return {
    id: row.id, owner: card(ctx.base, owner), imageUrl: pictureUrl(ctx.base, row.image), thumbnailUrl: pictureUrl(ctx.base, row.thumbnail), thumbHash: null,
    width: row.width, height: row.height, capturedAt: row.captured_at, createdAt: row.created_at, shop: row.shop, objectId: row.object_id,
    isCustomGame: custom, gameTitle: custom ? row.title : assets?.title ?? row.title, gameIconUrl: assets?.iconUrl ?? null,
    isSpoiler: row.spoiler === 1, isSensitive: false, description: row.description, descriptionModerationStatus: row.description ? "APPROVED" : null,
    likeCount: row.likes, commentCount: row.comments,
    likedByMe: ctx.userId !== null && db.get("SELECT 1 FROM screenshot_likes WHERE screenshot_id = ? AND user_id = ?", row.id, ctx.userId) !== undefined,
    commentsEnabled: row.comments_enabled === 1, canComment: mayComment(ctx.userId, row, owner), visibility: row.visibility,
    moderationStatus: "APPROVED", moderationReason: null,
  };
}

/** A screenshot at `/users/:id/screenshots/:shot`, if the viewer may see it. */
function shared(ctx: Ctx): { row: Row; owner: Row } {
  const owner = visibleUser(ctx.userId, ctx.params.id!);
  const row = db.get(`SELECT s.*, ${COUNTS} FROM screenshots s WHERE s.id = ? AND s.user_id = ? AND s.done = 1`, ctx.params.shot, owner.id);
  if (!row) throw missing();
  if (ctx.userId === owner.id) return { row, owner };
  if (!canSeeProfile(ctx.userId, owner) || !maySee(ctx.userId, owner.id, screenshotSettings(owner).screenshotsVisibility) || !maySee(ctx.userId, owner.id, row.visibility)) {
    throw new ApiError(403, "screenshots/private");
  }
  if (db.get(`SELECT 1 FROM screenshots s WHERE s.id = ? AND ${HIDDEN}`, row.id)) throw missing();
  return { row, owner };
}
function mine(ctx: Ctx): Row {
  const row = db.get(`SELECT s.*, ${COUNTS} FROM screenshots s WHERE s.id = ? AND s.user_id = ?`, ctx.params.shot, requireUser(ctx));
  if (!row) throw missing();
  return row;
}

/** A page: the cursor is how many the last pages held. */
function pageOf(ctx: Ctx, where: string, args: unknown[], fallback = 24) {
  const from = Math.max(0, Math.trunc(Number(ctx.query.get("cursor")) || 0));
  const size = take(ctx, fallback, 100);
  const order = ctx.query.get("sort") === "top" ? "likes DESC, s.captured_at DESC" : "s.captured_at DESC";
  const total = db.get(`SELECT COUNT(*) AS n FROM screenshots s WHERE ${where}`, ...args)!.n as number;
  const rows = db.all(`SELECT s.*, ${COUNTS} FROM screenshots s WHERE ${where} ORDER BY ${order}, s.id LIMIT ? OFFSET ?`, ...args, size, from);
  return { rows, total, nextCursor: from + size < total ? String(from + size) : null };
}
async function answer(ctx: Ctx, where: string, args: unknown[]) {
  const { rows, total, nextCursor } = pageOf(ctx, where, args);
  await ensureGames(rows.filter((row) => row.object_id).map((row) => ({ shop: row.shop, objectId: row.object_id })));
  return { items: rows.map((row) => view(ctx, row)), nextCursor, total, hiddenReason: null };
}

/** Which of an owner's screenshots this viewer sees, as SQL, or why none. */
function wall(ctx: Ctx, owner: Row): { where: string; hidden: string | null } {
  if (ctx.userId === owner.id) return { where: "s.user_id = ? AND s.done = 1", hidden: null };
  const friend = maySee(ctx.userId, owner.id, "FRIENDS");
  const { screenshotsVisibility } = screenshotSettings(owner);
  if (!canSeeProfile(ctx.userId, owner) || !maySee(ctx.userId, owner.id, screenshotsVisibility)) {
    const friends = screenshotsVisibility !== "PRIVATE" && owner.profile_visibility !== "PRIVATE";
    return { where: "", hidden: friends ? "FRIENDS_ONLY" : "PRIVATE" };
  }
  return { where: `s.user_id = ? AND s.done = 1 AND s.visibility IN ('PUBLIC'${friend ? ", 'FRIENDS'" : ""}) AND NOT ${HIDDEN}`, hidden: null };
}

const USER = "/users/:id/screenshots";
route("GET", USER, (ctx) => {
  const owner = visibleUser(ctx.userId, ctx.params.id!);
  const { where, hidden } = wall(ctx, owner);
  if (hidden) return { items: [], nextCursor: null, total: 0, hiddenReason: hidden };
  const [shop, objectId] = [ctx.query.get("shop"), ctx.query.get("objectId")];
  const filter = `${shop ? " AND s.shop = ?" : ""}${objectId ? " AND s.object_id = ?" : ""}`;
  return answer(ctx, where + filter, [owner.id, ...(shop ? [shop] : []), ...(objectId ? [objectId] : [])]);
});
route("GET", `${USER}/games`, async (ctx) => {
  const owner = visibleUser(ctx.userId, ctx.params.id!);
  const { where, hidden } = wall(ctx, owner);
  if (hidden) return { items: [] };
  // Custom games are one entry together: their titles are free text
  const rows = db.all(
    `SELECT s.shop, CASE WHEN s.shop = 'custom' THEN NULL ELSE s.object_id END AS game, MAX(s.title) AS title, COUNT(*) AS n FROM screenshots s WHERE ${where} GROUP BY s.shop, game ORDER BY n DESC`, owner.id,
  );
  await ensureGames(rows.filter((row) => row.game).map((row) => ({ shop: row.shop, objectId: row.game })));
  return {
    items: rows.map((row) => {
      const assets = row.game ? gameAssets(row.shop, row.game, row.title) : null;
      return { shop: row.shop, objectId: row.game, title: assets?.title ?? row.title, iconUrl: assets?.iconUrl ?? null, count: row.n };
    }),
  };
});
route("GET", `${USER}/:shot`, async (ctx) => {
  const { row } = shared(ctx);
  if (row.object_id) await ensureGame(row.shop, row.object_id);
  return view(ctx, row);
});
route("GET", "/games/:shop/:objectId/screenshots", (ctx) => {
  const viewer = ctx.userId ?? "";
  // Everybody's public ones, friends' when they allow it, and the viewer's own
  const friends = `EXISTS (SELECT 1 FROM friendships f WHERE f.status = 'ACCEPTED' AND ((f.a = s.user_id AND f.b = ?) OR (f.b = s.user_id AND f.a = ?)))`;
  const level = (setting: string) => `(${setting} = 'PUBLIC' OR (${setting} = 'FRIENDS' AND ${friends}))`;
  const user = (column: string) => `(SELECT ${column} FROM users u WHERE u.id = s.user_id)`;
  const where = `s.shop = ? AND s.object_id = ? AND s.done = 1 AND (s.user_id = ? OR (
    ${level("s.visibility")} AND ${level(user("u.profile_visibility"))} AND ${level(user("COALESCE(json_extract(u.settings, '$.screenshotsVisibility'), 'PUBLIC')"))} AND NOT ${HIDDEN}
    AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.user_id = s.user_id AND b.blocked_id = ?) OR (b.user_id = ? AND b.blocked_id = s.user_id))))`;
  return answer(ctx, where, [ctx.params.shop, ctx.params.objectId, viewer, viewer, viewer, viewer, viewer, viewer, viewer, viewer, viewer]);
});
route("GET", "/profile/screenshots", (ctx) => {
  const userId = requireUser(ctx);
  const [shop, objectId] = [ctx.query.get("shop"), ctx.query.get("objectId")];
  return answer(ctx, `s.user_id = ? AND s.done = 1${shop ? " AND s.shop = ?" : ""}${objectId ? " AND s.object_id = ?" : ""}`, [userId, ...(shop ? [shop] : []), ...(objectId ? [objectId] : [])]);
});

// ---- upload: reserve, PUT both files, complete

const text = (value: unknown, max: number) => (typeof value === "string" && value.trim() ? value.trim().slice(0, max) : null);

route("POST", "/presigned-urls/screenshot", async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const clientId = String(body.clientId ?? "");
  const shop = String(body.shop ?? "");
  if (!/^[\w-]{1,100}$/.test(clientId) || !/^[a-z]{1,30}$/.test(shop)) throw new ApiError(400, "request/bad-body");
  const imageLength = sizeOf(body.imageLength, 15 * MB, "screenshots/too-large");
  const thumbnailLength = sizeOf(body.thumbnailLength, 2 * MB, "screenshots/too-large");
  const side = (value: unknown) => Math.min(20_000, Math.max(1, Math.trunc(Number(value) || 1)));
  const known = db.get("SELECT * FROM screenshots WHERE user_id = ? AND client_id = ?", userId, clientId);
  if (known?.done) throw new ApiError(409, "screenshots/already-uploaded");
  rateLimit(`screenshot:${userId}`, 200, 60 * 60_000);
  await assertRoom(userId, imageLength + thumbnailLength);
  if (known) db.run("DELETE FROM screenshots WHERE id = ?", known.id);
  const id = longId();
  const [image, thumbnail] = [`private/${userId}/${longId()}`, `private/${userId}/${longId()}`];
  const captured = new Date(body.capturedAt).getTime();
  const objectId = body.objectId === undefined || body.objectId === null ? null : String(body.objectId).slice(0, 200);
  const title = shop === "custom"
    ? text(body.customGameTitle, 200)
    : (objectId && db.get("SELECT title FROM library WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId)?.title) || null;
  db.run(
    `INSERT INTO screenshots (id, user_id, client_id, shop, object_id, title, image, thumbnail, width, height, description, spoiler, visibility, comments_enabled, captured_at, created_at)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    id, userId, clientId, shop, objectId, title, image, thumbnail, side(body.width), side(body.height), text(body.description, 500), body.isSpoiler === true ? 1 : 0,
    visibilityOf(body.visibility ?? "PRIVATE", "screenshots/bad-visibility"), body.commentsEnabled === false ? 0 : 1,
    captured > 0 ? Math.min(captured, Date.now()) : Date.now(), Date.now(),
  );
  return { id, presignedUrl: uploadUrl(ctx.base, image, imageLength), thumbnailPresignedUrl: uploadUrl(ctx.base, thumbnail, thumbnailLength) };
});
route("POST", "/profile/screenshots/:shot/complete", async (ctx) => {
  const row = mine(ctx);
  if (!row.done) {
    if (!fileExists(row.image) || !fileExists(row.thumbnail)) throw new ApiError(409, "screenshots/upload-incomplete");
    const [image, thumbnail] = [await readPicture(row.image), await readPicture(row.thumbnail)];
    if (image?.type !== "image/jpeg" || thumbnail?.type !== "image/jpeg") throw new ApiError(422, "screenshots/upload-mismatch");
    db.run("UPDATE screenshots SET done = 1, width = ?, height = ? WHERE id = ?", image.width, image.height, row.id);
    giveBadges(row.user_id);
  }
  return { id: row.id, moderationStatus: "APPROVED", moderationReason: null };
});

route("PATCH", "/profile/screenshots/:shot", async (ctx) => {
  const row = mine(ctx);
  const body = await ctx.json();
  const flag = (value: unknown, now: number) => (typeof value === "boolean" ? (value ? 1 : 0) : now);
  db.run(
    "UPDATE screenshots SET visibility = ?, comments_enabled = ?, spoiler = ?, title = ?, description = ? WHERE id = ?",
    body.visibility === undefined ? row.visibility : visibilityOf(body.visibility, "screenshots/bad-visibility"),
    flag(body.commentsEnabled, row.comments_enabled), flag(body.isSpoiler, row.spoiler),
    body.customGameTitle === undefined || row.shop !== "custom" ? row.title : text(body.customGameTitle, 200),
    body.description === undefined ? row.description : text(body.description, 500), row.id,
  );
  return view(ctx, mine(ctx));
});
route("DELETE", "/profile/screenshots/:shot", async (ctx) => {
  const row = mine(ctx);
  db.run("DELETE FROM screenshots WHERE id = ?", row.id);
  for (const key of [row.image, row.thumbnail]) await removeFile(key);
  return {};
});

// ---- likes, reports, comments

const about = (row: Row): Record<string, string> => {
  const title = row.shop === "custom" || !row.object_id ? row.title ?? "" : gameAssets(row.shop, row.object_id, row.title).title;
  return { screenshotId: row.id, ownerId: row.user_id, ...(row.shop === "custom" ? { customGameTitle: title } : { gameTitle: title }) };
};
/** Tells once for a series: an unread notice of the same screenshot is replaced. */
function tell(userId: string, type: string, row: Row, more: Record<string, string>, by: string) {
  db.run("DELETE FROM notifications WHERE user_id = ? AND type = ? AND is_read = 0 AND json_extract(variables, '$.screenshotId') = ?", userId, type, row.id);
  notify(userId, type, { ...about(row), ...more }, findUser(by)!.profile_image, `/profile/${row.user_id}?tab=screenshots&screenshot=${row.id}`);
}

route("POST", `${USER}/:shot/like`, (ctx) => {
  const userId = requireUser(ctx);
  const { row, owner } = shared(ctx);
  rateLimit(`like:${userId}`, 60, 60_000);
  const { changes } = db.run("DELETE FROM screenshot_likes WHERE screenshot_id = ? AND user_id = ?", row.id, userId);
  if (!changes) {
    db.run("INSERT INTO screenshot_likes VALUES (?, ?, ?)", row.id, userId, Date.now());
    if (owner.id !== userId) tell(owner.id, "SCREENSHOT_LIKE", row, { likeCount: String(row.likes + 1) }, userId);
  }
  return { likedByMe: !changes, likeCount: row.likes + (changes ? -1 : 1) };
});
function report(ctx: Ctx, kind: string, owner: string) {
  const userId = requireUser(ctx);
  if (owner === userId) throw new ApiError(400, "screenshots/cannot-report-own");
  if (db.get("SELECT 1 FROM feedback WHERE user_id = ? AND kind = ? AND done = 0", userId, kind)) throw new ApiError(409, "screenshots/already-reported");
  return keepNote(ctx, kind);
}
route("POST", `${USER}/:shot/report`, (ctx) => {
  const { row } = shared(ctx);
  return report(ctx, `report screenshot ${row.id} of ${row.user_id}`, row.user_id);
});

const COMMENTS = `${USER}/:shot/comments`;
const VOTES = `
  (SELECT COUNT(*) FROM screenshot_comment_votes WHERE comment_id = c.id AND vote = 1) AS up,
  (SELECT COUNT(*) FROM screenshot_comment_votes WHERE comment_id = c.id AND vote = -1) AS down`;
function comment(ctx: Ctx, row: Row, owner: string) {
  const vote = ctx.userId ? db.get("SELECT vote FROM screenshot_comment_votes WHERE comment_id = ? AND user_id = ?", row.id, ctx.userId)?.vote : 0;
  const own = row.user_id === ctx.userId;
  return {
    id: row.id, bodyHtml: row.html, createdAt: row.created_at, editedAt: row.edited_at, author: card(ctx.base, findUser(row.user_id)!), upvotes: row.up, downvotes: row.down,
    myVote: vote === 1 ? "UPVOTE" : vote === -1 ? "DOWNVOTE" : null, isHidden: false, isOwn: own, canDelete: own || owner === ctx.userId, moderation: null,
  };
}
function requireComment(ctx: Ctx, shot: string): Row {
  const row = db.get(`SELECT c.*, ${VOTES} FROM screenshot_comments c WHERE c.id = ? AND c.screenshot_id = ?`, ctx.params.comment, shot);
  if (!row) throw new ApiError(404, "screenshots/comment-not-found");
  return row;
}
function commentBody(html: unknown) {
  const clean = sanitizeHtml(typeof html === "string" ? html : "");
  const words = plainText(clean);
  if (!words || words.length > 500 || clean.length > 5000) throw new ApiError(400, "screenshots/bad-comment");
  return clean;
}
route("GET", COMMENTS, (ctx) => {
  const { row, owner } = shared(ctx);
  const from = Math.max(0, Math.trunc(Number(ctx.query.get("cursor")) || 0));
  const size = take(ctx, 20, 100);
  const order = ctx.query.get("sort") === "top" ? "up - down DESC, c.created_at DESC" : "c.created_at DESC";
  const seen = "c.screenshot_id = ? AND NOT EXISTS (SELECT 1 FROM blocks b WHERE b.user_id = ? AND b.blocked_id = c.user_id)";
  const total = db.get(`SELECT COUNT(*) AS n FROM screenshot_comments c WHERE ${seen}`, row.id, ctx.userId ?? "")!.n as number;
  const rows = db.all(`SELECT c.*, ${VOTES} FROM screenshot_comments c WHERE ${seen} ORDER BY ${order}, c.id LIMIT ? OFFSET ?`, row.id, ctx.userId ?? "", size, from);
  return { items: rows.map((entry) => comment(ctx, entry, owner.id)), total, nextCursor: from + size < total ? String(from + size) : null };
});
route("POST", COMMENTS, async (ctx) => {
  const userId = requireUser(ctx);
  const { row, owner } = shared(ctx);
  if (!row.comments_enabled) throw new ApiError(403, "screenshots/comments-disabled");
  if (!mayComment(userId, row, owner)) throw new ApiError(403, "screenshots/comment-not-allowed");
  const html = commentBody((await ctx.json()).bodyHtml);
  try {
    rateLimit(`comment:${userId}`, 20, 10 * 60_000);
  } catch {
    throw new ApiError(429, "screenshots/comment-rate-limited");
  }
  ctx.params.comment = longId();
  db.run("INSERT INTO screenshot_comments VALUES (?, ?, ?, ?, ?, NULL)", ctx.params.comment, row.id, userId, html, Date.now());
  if (owner.id !== userId) tell(owner.id, "SCREENSHOT_COMMENT", row, { commentCount: String(row.comments + 1) }, userId);
  return comment(ctx, requireComment(ctx, row.id), owner.id);
});
route("PATCH", `${COMMENTS}/:comment`, async (ctx) => {
  const userId = requireUser(ctx);
  const { row, owner } = shared(ctx);
  const entry = requireComment(ctx, row.id);
  if (entry.user_id !== userId) throw new ApiError(403, "screenshots/comment-not-allowed");
  db.run("UPDATE screenshot_comments SET html = ?, edited_at = ? WHERE id = ?", commentBody((await ctx.json()).bodyHtml), Date.now(), entry.id);
  return comment(ctx, requireComment(ctx, row.id), owner.id);
});
route("DELETE", `${COMMENTS}/:comment`, (ctx) => {
  const userId = requireUser(ctx);
  const { row, owner } = shared(ctx);
  const entry = requireComment(ctx, row.id);
  if (entry.user_id !== userId && owner.id !== userId) throw new ApiError(403, "screenshots/comment-not-allowed");
  db.run("DELETE FROM screenshot_comments WHERE id = ?", entry.id);
  return {};
});
for (const [name, value] of [["upvote", 1], ["downvote", -1]] as const) {
  route("PUT", `${COMMENTS}/:comment/${name}`, (ctx) => {
    const userId = requireUser(ctx);
    const { row } = shared(ctx);
    const entry = requireComment(ctx, row.id);
    if (hasBlocked(entry.user_id, userId)) throw new ApiError(404, "screenshots/comment-not-found");
    const before = db.get("SELECT vote FROM screenshot_comment_votes WHERE comment_id = ? AND user_id = ?", entry.id, userId)?.vote;
    if (before === value) db.run("DELETE FROM screenshot_comment_votes WHERE comment_id = ? AND user_id = ?", entry.id, userId);
    else db.run("INSERT OR REPLACE INTO screenshot_comment_votes VALUES (?, ?, ?)", entry.id, userId, value);
    const now = requireComment(ctx, row.id);
    if (value === 1 && before !== 1 && entry.user_id !== userId) tell(entry.user_id, "SCREENSHOT_COMMENT_UPVOTE", row, { upvoteCount: String(now.up) }, userId);
    return { upvotes: now.up, downvotes: now.down };
  });
}
route("POST", `${COMMENTS}/:comment/report`, (ctx) => {
  const { row } = shared(ctx);
  const entry = requireComment(ctx, row.id);
  return report(ctx, `report comment ${entry.id} of ${entry.user_id}`, entry.user_id);
});
