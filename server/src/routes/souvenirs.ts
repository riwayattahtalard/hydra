// Souvenirs: the picture taken when an achievement unlocks. The app reserves
// the upload, sends the picture, then names it with the achievements
// (`keepSouvenirs`, called by PUT /profile/games/achievements).

import { requireUser } from "../auth.ts";
import { db, type Row } from "../db.ts";
import { assertRoom, fileExists, removeFile, uploadUrl } from "../files.ts";
import { cached } from "../catalogue/games.ts";
import { ApiError, list, rateLimit, route, skip, take, type Ctx } from "../http.ts";
import { achievementsOf, ensureGames, gameAssets, type Achievement } from "../library.ts";
import { canSeeProfile, findUser, visibleUser } from "../people.ts";
import { maySee, pictureUrl, readPicture, sizeOf, visibilityOf } from "../pictures.ts";
import { longId, parseJson, sha256 } from "../util.ts";
import { keepNote } from "./misc.ts";
import { notify } from "./notifications.ts";

const MB = 1024 * 1024;
/** Achievements this share of players have, or fewer, are rare. */
const RARE_PERCENT = 10;

/** Always the same place for the same souvenir, so a retry finds its picture. */
const keyOf = (userId: string, clientId: string) => `private/${userId}/${sha256(`souvenir ${clientId}`).slice(0, 32)}`;
const clientIdOf = (value: unknown) => {
  if (typeof value !== "string" || !value || value.length > 100) throw new ApiError(400, "request/bad-body");
  return value;
};

route("POST", "/presigned-urls/achievement-image", async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const clientId = clientIdOf(body.clientId);
  if (!db.get("SELECT 1 FROM library WHERE id = ? AND user_id = ?", String(body.remoteGameId ?? ""), userId)) throw new ApiError(404, "game/not-found");
  const length = sizeOf(body.imageLength, 15 * MB, "achievements/souvenir-upload-too-large");
  const imageKey = keyOf(userId, clientId);
  const there = fileExists(imageKey);
  if (!there) await assertRoom(userId, length);
  return { imageKey, status: there ? "uploaded" : "pending", presignedUrl: uploadUrl(ctx.base, imageKey, length), expiresAt: new Date(Date.now() + 60 * 60_000).toISOString() };
});

/** Keeps the souvenirs sent with a game's achievements; the app waits for each `{clientId, id}`. */
export async function keepSouvenirs(userId: string, game: Row, given: unknown) {
  const kept = [];
  for (const entry of Array.isArray(given) ? given.slice(0, 50) : []) {
    const clientId = clientIdOf(entry?.clientId);
    const known = db.get("SELECT id FROM souvenirs WHERE user_id = ? AND client_id = ?", userId, clientId);
    if (known) {
      kept.push({ clientId, id: known.id });
      continue;
    }
    const image = keyOf(userId, clientId);
    if (entry.imageKey !== image) throw new ApiError(409, "reservation_mismatch");
    if (!fileExists(image)) throw new ApiError(409, "achievements/souvenir-upload-deleted");
    const picture = await readPicture(image);
    if (!picture) {
      await removeFile(image);
      throw new ApiError(409, "achievements/souvenir-upload-deleted");
    }
    const names = (Array.isArray(entry.achievementNames) ? entry.achievementNames : []).filter((name: unknown) => typeof name === "string" && name.length <= 300).slice(0, 100);
    if (!names.length) throw new ApiError(409, "achievement_not_found");
    const taken = db.all("SELECT names FROM souvenirs WHERE user_id = ? AND shop = ? AND object_id = ?", userId, game.shop, game.object_id)
      .flatMap((row) => parseJson<string[]>(row.names, [])).map((name) => name.toUpperCase());
    if (names.some((name: string) => taken.includes(name.toUpperCase()))) throw new ApiError(409, "achievement_already_assigned");
    const captured = new Date(entry.capturedAt).getTime();
    const id = longId();
    db.run(
      "INSERT INTO souvenirs (id, user_id, client_id, shop, object_id, image, type, names, captured_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
      id, userId, clientId, game.shop, game.object_id, image, picture.type, JSON.stringify(names), captured > 0 ? Math.min(captured, Date.now()) : Date.now(), Date.now(),
    );
    kept.push({ clientId, id });
  }
  return kept;
}

const HIDDEN = "EXISTS (SELECT 1 FROM library l WHERE l.user_id = s.user_id AND l.shop = s.shop AND l.object_id = s.object_id AND (l.hidden OR l.concealed))";
const LIKES = "(SELECT COUNT(*) FROM souvenir_likes WHERE souvenir_id = s.id) AS likes";
/** The rarer the achievement, the more points it gives. */
const rarity = (row: Row) => {
  const points = cached<Record<string, number>>(`points:${row.object_id}`);
  return Math.max(0, ...parseJson<string[]>(row.names, []).map((name) => (row.shop === "steam" && points?.[name.toUpperCase()]) || 0));
};

function view(ctx: Ctx, row: Row, texts: Map<string, Achievement[]>) {
  const names = parseJson<string[]>(row.names, []);
  const known = texts.get(`${row.shop}:${row.object_id}`) ?? [];
  const assets = gameAssets(row.shop, row.object_id, row.title);
  return {
    id: row.id, gameId: row.game_id ?? `${row.shop}:${row.object_id}`, shop: row.shop, objectId: row.object_id, gameTitle: assets.title, gameIconUrl: assets.iconUrl,
    imageUrl: pictureUrl(ctx.base, row.image, row.type), primaryAchievementName: names[0],
    achievements: names.map((name) => {
      const found = known.find((entry) => entry.name.toUpperCase() === name.toUpperCase());
      const unlocked = db.get("SELECT unlock_time FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ? AND name = ?", row.user_id, row.shop, row.object_id, name);
      const percent = found?.globalUnlockPercentage;
      return {
        name, displayName: found?.displayName ?? name, description: found?.description ?? "", achievementIcon: found?.icon ?? null,
        unlockTime: unlocked?.unlock_time ?? row.captured_at, isPlatinum: false, isRare: typeof percent === "number" && percent <= RARE_PERCENT,
      };
    }),
    capturedAt: row.captured_at, visibility: row.visibility, likeCount: row.likes, gameContentDescriptorIds: [],
    likedByMe: ctx.userId !== null && db.get("SELECT 1 FROM souvenir_likes WHERE souvenir_id = ? AND user_id = ?", row.id, ctx.userId) !== undefined,
  };
}

const USER = "/users/:id/souvenirs";
route("GET", USER, async (ctx) => {
  const owner = visibleUser(ctx.userId, ctx.params.id!);
  const own = owner.id === ctx.userId;
  if (!canSeeProfile(ctx.userId, owner) || !maySee(ctx.userId, owner.id, owner.souvenirs_visibility)) {
    const friends = owner.souvenirs_visibility !== "PRIVATE" && owner.profile_visibility !== "PRIVATE";
    return { items: [], total: 0, hasReachedLimit: false, hiddenReason: friends ? "FRIENDS_ONLY" : "PRIVATE" };
  }
  const shops = list(ctx, "shop");
  const where = `s.user_id = ?${own ? "" : ` AND s.visibility = 'PUBLIC' AND NOT ${HIDDEN}`}${shops.length ? " AND s.shop IN (SELECT value FROM json_each(?))" : ""}`;
  const args = [owner.id, ...(shops.length ? [JSON.stringify(shops)] : [])];
  const sort = ctx.query.get("sortBy");
  const [size, from] = [take(ctx, 24, 100), skip(ctx)];
  const all = db.all(
    `SELECT s.*, ${LIKES}, l.id AS game_id, l.title FROM souvenirs s LEFT JOIN library l ON l.user_id = s.user_id AND l.shop = s.shop AND l.object_id = s.object_id
     WHERE ${where} ORDER BY s.captured_at ${sort === "oldest" ? "" : "DESC"}, s.id`, ...args,
  );
  if (sort === "rare") all.sort((a, b) => rarity(b) - rarity(a));
  const rows = all.slice(from, from + size);
  const games = [...new Map(rows.map((row) => [`${row.shop}:${row.object_id}`, { shop: row.shop as string, objectId: row.object_id as string }]))];
  await ensureGames(games.map(([, game]) => game));
  const texts = new Map(await Promise.all(games.map(async ([key, game]) =>
    [key, await achievementsOf(game.shop, game.objectId, ctx.query.get("language")).catch(() => [])] as [string, Achievement[]])));
  return {
    items: rows.map((row) => view(ctx, row, texts)), total: all.length, hasReachedLimit: false, hiddenReason: null,
  };
});

function shared(ctx: Ctx): Row {
  const owner = visibleUser(ctx.userId, ctx.params.id!);
  const row = db.get(`SELECT s.*, ${LIKES} FROM souvenirs s WHERE s.id = ? AND s.user_id = ?`, ctx.params.souvenir, owner.id);
  const open = row && (owner.id === ctx.userId || (row.visibility === "PUBLIC" && canSeeProfile(ctx.userId, owner) && maySee(ctx.userId, owner.id, owner.souvenirs_visibility)
    && !db.get(`SELECT 1 FROM souvenirs s WHERE s.id = ? AND ${HIDDEN}`, row.id)));
  if (!open) throw new ApiError(404, "achievements/souvenir-not-found");
  return row;
}
route("POST", `${USER}/:souvenir/like`, (ctx) => {
  const userId = requireUser(ctx);
  const row = shared(ctx);
  rateLimit(`like:${userId}`, 60, 60_000);
  const { changes } = db.run("DELETE FROM souvenir_likes WHERE souvenir_id = ? AND user_id = ?", row.id, userId);
  if (!changes) {
    db.run("INSERT INTO souvenir_likes VALUES (?, ?, ?)", row.id, userId, Date.now());
    if (row.user_id !== userId) {
      const { title } = gameAssets(row.shop, row.object_id);
      db.run("DELETE FROM notifications WHERE user_id = ? AND type = 'SOUVENIR_LIKE' AND is_read = 0 AND json_extract(variables, '$.souvenirId') = ?", row.user_id, row.id);
      notify(row.user_id, "SOUVENIR_LIKE", { gameTitle: title, likeCount: String(row.likes + 1), souvenirId: row.id }, findUser(userId)!.profile_image, `/profile/${row.user_id}`);
    }
  }
  return { likedByMe: !changes, likeCount: row.likes + (changes ? -1 : 1) };
});
route("POST", `${USER}/:souvenir/report`, (ctx) => {
  const row = shared(ctx);
  if (row.user_id === requireUser(ctx)) throw new ApiError(400, "achievements/cannot-report-own");
  return keepNote(ctx, `report souvenir ${row.id} of ${row.user_id}`);
});

function mine(ctx: Ctx): Row {
  const row = db.get("SELECT * FROM souvenirs WHERE id = ? AND user_id = ?", ctx.params.souvenir, requireUser(ctx));
  if (!row) throw new ApiError(404, "achievements/souvenir-not-found");
  return row;
}
route("PATCH", "/profile/souvenirs/:souvenir/visibility", async (ctx) => {
  const { id } = mine(ctx);
  const visibility = visibilityOf((await ctx.json()).visibility, "achievements/bad-visibility", ["PUBLIC", "PRIVATE"]);
  db.run("UPDATE souvenirs SET visibility = ? WHERE id = ?", visibility, id);
  return { id, visibility };
});
route("DELETE", "/profile/souvenirs/:souvenir", async (ctx) => {
  const row = mine(ctx);
  db.run("DELETE FROM souvenirs WHERE id = ?", row.id);
  await removeFile(row.image);
  return {};
});
