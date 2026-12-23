import { requireUser } from "../auth.ts";
import { giveBadges } from "../badges.ts";
import { db, type Row } from "../db.ts";
import { ApiError, rateLimit, route, skip, take, type Ctx } from "../http.ts";
import { ensureGame, gameAssets } from "../library.ts";
import { card, findUser, hasBlocked } from "../people.ts";
import { nowIso, shortId } from "../util.ts";
import { plainText, sanitizeHtml } from "./html.ts";
import { notify } from "./notifications.ts";

const COUNTS = `
  (SELECT COUNT(*) FROM review_votes WHERE review_id = r.id AND vote = 1) AS up,
  (SELECT COUNT(*) FROM review_votes WHERE review_id = r.id AND vote = -1) AS down,
  (SELECT COUNT(*) FROM reviews WHERE parent_id = r.id) AS answer_count`;
const SORTS: Record<string, string> = {
  newest: "r.created_at DESC", oldest: "r.created_at", score_high: "r.score DESC, r.created_at DESC", score_low: "r.score, r.created_at DESC",
  most_voted: "up - down DESC, r.created_at DESC",
};

function view(ctx: Ctx, row: Row) {
  const vote = ctx.userId ? db.get("SELECT vote FROM review_votes WHERE review_id = ? AND user_id = ?", row.id, ctx.userId)?.vote : 0;
  const played = db.get("SELECT play_time + import_time AS play_time FROM library WHERE user_id = ? AND shop = ? AND object_id = ? AND hidden = 0 AND concealed = 0", row.user_id, row.shop, row.object_id);
  return {
    id: row.id, createdAt: row.created_at, updatedAt: row.updated_at, user: card(ctx.base, findUser(row.user_id)!),
    upvotes: row.up, downvotes: row.down, hasUpvoted: vote === 1, hasDownvoted: vote === -1,
    isBlocked: ctx.userId ? hasBlocked(ctx.userId, row.user_id) : false, detectedLanguage: null, translations: {},
    ...(row.parent_id
      ? { answerHtml: row.html }
      : { reviewHtml: row.html, score: row.score, answerCount: row.answer_count, playTimeInSeconds: played?.play_time ?? null }),
  };
}
const answersOf = (ctx: Ctx, id: string, size: number, from: number) =>
  db.all(`SELECT r.*, ${COUNTS} FROM reviews r WHERE r.parent_id = ? ORDER BY r.created_at LIMIT ? OFFSET ?`, id, size, from).map((row) => view(ctx, row));

function requireReview(ctx: Ctx, id: string, parent: string | null): Row {
  const row = db.get(`SELECT r.*, ${COUNTS} FROM reviews r WHERE r.id = ? AND r.shop = ? AND r.object_id = ? AND r.parent_id IS ?`, id, ctx.params.shop, ctx.params.objectId, parent);
  if (!row) throw new ApiError(404, "review/not-found");
  return row;
}
function body(html: unknown): string {
  const clean = sanitizeHtml(typeof html === "string" ? html : "");
  if (!plainText(clean) || clean.length > 20_000) throw new ApiError(400, "review/bad-text");
  return clean;
}

/** A person's reviews, with the game of each. */
export async function reviewsOf(ctx: Ctx, userId: string) {
  const rows = db.all(`SELECT r.*, ${COUNTS} FROM reviews r WHERE r.user_id = ? AND r.parent_id IS NULL ORDER BY r.created_at DESC LIMIT ? OFFSET ?`, userId, take(ctx, 12, 100), skip(ctx));
  for (const row of rows) await ensureGame(row.shop, row.object_id);
  return {
    totalCount: db.get("SELECT COUNT(*) AS n FROM reviews WHERE user_id = ? AND parent_id IS NULL", userId)!.n,
    reviews: rows.map((row) => ({ ...view(ctx, row), game: gameAssets(row.shop, row.object_id) })),
  };
}
export const reviewStats = (shop: string, objectId: string) =>
  db.get("SELECT COUNT(*) AS count, AVG(score) AS score FROM reviews WHERE shop = ? AND object_id = ? AND parent_id IS NULL AND slug = ''", shop, objectId)!;

const PATH = "/games/:shop/:objectId/reviews";
const slugOf = (value: unknown) => (typeof value === "string" ? value.slice(0, 100) : "");

route("GET", PATH, (ctx) => {
  const { shop, objectId } = ctx.params;
  const slug = slugOf(ctx.query.get("recompilationSlug"));
  const order = SORTS[ctx.query.get("sortBy") ?? "newest"] ?? SORTS.newest;
  const rows = db.all(
    `SELECT r.*, ${COUNTS} FROM reviews r WHERE r.shop = ? AND r.object_id = ? AND r.slug = ? AND r.parent_id IS NULL ORDER BY ${order} LIMIT ? OFFSET ?`,
    shop, objectId, slug, take(ctx, 20, 100), skip(ctx),
  );
  return {
    totalCount: db.get("SELECT COUNT(*) AS n FROM reviews WHERE shop = ? AND object_id = ? AND slug = ? AND parent_id IS NULL", shop, objectId, slug)!.n,
    reviews: rows.map((row) => ({ ...view(ctx, row), answers: answersOf(ctx, row.id, 3, 0) })),
  };
});
route("GET", `${PATH}/check`, (ctx) => ({
  hasReviewed: db.get(
    "SELECT 1 FROM reviews WHERE user_id = ? AND shop = ? AND object_id = ? AND slug = ? AND parent_id IS NULL",
    requireUser(ctx), ctx.params.shop, ctx.params.objectId, slugOf(ctx.query.get("recompilationSlug")),
  ) !== undefined,
}));
route("POST", PATH, async (ctx) => {
  const userId = requireUser(ctx);
  const input = await ctx.json();
  if (!Number.isInteger(input.score) || input.score < 1 || input.score > 5) throw new ApiError(400, "review/bad-score");
  const html = body(input.reviewHtml);
  rateLimit(`review:${userId}`, 20, 60 * 60_000);
  const [id, now] = [shortId(16), nowIso()];
  const { changes } = db.run(
    "INSERT OR IGNORE INTO reviews VALUES (?, NULL, ?, ?, ?, ?, ?, ?, ?, ?)",
    id, userId, ctx.params.shop, ctx.params.objectId, slugOf(input.recompilationSlug), html, input.score, now, now,
  );
  if (!changes) throw new ApiError(409, "review/already-reviewed");
  giveBadges(userId);
  return view(ctx, requireReview(ctx, id, null));
});

function remove(ctx: Ctx, id: string, parent: string | null) {
  if (requireReview(ctx, id, parent).user_id !== requireUser(ctx)) throw new ApiError(403, "review/not-yours");
  db.run("DELETE FROM reviews WHERE id = ?", id);
  return {};
}
function vote(ctx: Ctx, id: string, parent: string | null, value: 1 | -1) {
  const userId = requireUser(ctx);
  const row = requireReview(ctx, id, parent);
  const before = db.get("SELECT vote FROM review_votes WHERE review_id = ? AND user_id = ?", id, userId)?.vote;
  if (before === value) db.run("DELETE FROM review_votes WHERE review_id = ? AND user_id = ?", id, userId);
  else db.run("INSERT OR REPLACE INTO review_votes (review_id, user_id, vote, created_at) VALUES (?, ?, ?, ?)", id, userId, value, Date.now());
  const now = requireReview(ctx, id, parent);
  if (value === 1 && before !== 1 && row.user_id !== userId) {
    const assets = gameAssets(row.shop, row.object_id);
    notify(row.user_id, parent ? "REVIEW_ANSWER_UPVOTE" : "REVIEW_UPVOTE", { gameTitle: assets.title, upvoteCount: String(now.up) }, assets.iconUrl, `/game/${row.shop}/${encodeURIComponent(row.object_id)}`);
  }
  return { upvotes: now.up, downvotes: now.down };
}

route("DELETE", `${PATH}/:review`, (ctx) => remove(ctx, ctx.params.review!, null));
route("PUT", `${PATH}/:review/upvote`, (ctx) => vote(ctx, ctx.params.review!, null, 1));
route("PUT", `${PATH}/:review/downvote`, (ctx) => vote(ctx, ctx.params.review!, null, -1));
route("GET", `${PATH}/:review/answers`, (ctx) => {
  const row = requireReview(ctx, ctx.params.review!, null);
  return { answers: answersOf(ctx, row.id, take(ctx, 10, 100), skip(ctx)), totalCount: row.answer_count };
});
route("POST", `${PATH}/:review/answers`, async (ctx) => {
  const userId = requireUser(ctx);
  const review = requireReview(ctx, ctx.params.review!, null);
  if (hasBlocked(review.user_id, userId)) throw new ApiError(404, "review/not-found");
  const html = body((await ctx.json()).answerHtml);
  rateLimit(`review:${userId}`, 20, 60 * 60_000);
  const [id, now] = [shortId(16), nowIso()];
  db.run("INSERT INTO reviews VALUES (?, ?, ?, ?, ?, ?, ?, NULL, ?, ?)", id, review.id, userId, review.shop, review.object_id, review.slug, html, now, now);
  if (review.user_id !== userId) {
    const assets = gameAssets(review.shop, review.object_id);
    notify(review.user_id, "REVIEW_ANSWER", { gameTitle: assets.title, answerAuthorDisplayName: findUser(userId)!.display_name }, findUser(userId)!.profile_image, `/game/${review.shop}/${encodeURIComponent(review.object_id)}`);
  }
  return view(ctx, requireReview(ctx, id, review.id));
});
route("DELETE", `${PATH}/:review/answers/:answer`, (ctx) => remove(ctx, ctx.params.answer!, ctx.params.review!));
route("PUT", `${PATH}/:review/answers/:answer/upvote`, (ctx) => vote(ctx, ctx.params.answer!, ctx.params.review!, 1));
route("PUT", `${PATH}/:review/answers/:answer/downvote`, (ctx) => vote(ctx, ctx.params.answer!, ctx.params.review!, -1));
