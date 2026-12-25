import { requireUser } from "../auth.ts";
import { badgesOf, giveBadges } from "../badges.ts";
import { config } from "../config.ts";
import { db, type Row } from "../db.ts";
import { removeFile, reserveImage, storedImage, usedBytes } from "../files.ts";
import { ApiError, list, route, skip, str, take, type Ctx } from "../http.ts";
import { achievementsOf, gameAssets, resolveRows, userGames } from "../library.ts";
import { canSeeProfile, card, findUser, friendIds, friendship, openUser, visibleUser } from "../people.ts";
import { currentSession, isOnline } from "../realtime.ts";
import { isAdmin } from "../support.ts";
import { parseJson } from "../util.ts";
import { sanitizeHtml } from "./html.ts";
import { reviewsOf } from "./reviews.ts";
import { COMMENT_POLICIES, screenshotSettings } from "./screenshots.ts";

const MB = 1024 * 1024;
const QUIRKS = { backupsPerGameLimit: 100 };
const VISIBILITIES = ["PUBLIC", "FRIENDS", "PRIVATE"];

/** The disk is yours: every account has what Hydra sells as a subscription. */
const SUBSCRIPTION = {
  id: "marelle", status: "active", plan: { id: "marelle", name: "Marelle" }, expiresAt: "2099-12-31T00:00:00.000Z", paymentMethod: "pix",
};

const karma = (userId: string) =>
  db.get("SELECT COALESCE(SUM(v.vote), 0) AS sum FROM review_votes v JOIN reviews r ON r.id = v.review_id WHERE r.user_id = ? AND v.user_id <> ?", userId, userId)!.sum as number;

export function currentGame(base: string, viewer: string | null, user: Row) {
  const session = currentSession(user.id);
  if (!session || !canSeeProfile(viewer, user)) return null;
  const row = db.get("SELECT title, hidden, concealed FROM library WHERE user_id = ? AND shop = ? AND object_id = ?", user.id, session.shop, session.objectId);
  if (row && (row.hidden || row.concealed) && viewer !== user.id) return null;
  return { ...gameAssets(session.shop, session.objectId, row?.title), sessionDurationInSeconds: session.seconds };
}

function me(ctx: Ctx, userId: string) {
  const user = findUser(userId)!;
  const settings = parseJson<Row>(user.settings, {});
  return {
    ...card(ctx.base, user),
    username: user.username,
    email: user.email ?? "",
    bio: user.bio,
    profileVisibility: user.profile_visibility,
    souvenirsVisibility: user.souvenirs_visibility,
    ...screenshotSettings(user),
    allowCloudGifts: settings.allowCloudGifts ?? false,
    workwondersJwt: "",
    subscription: SUBSCRIPTION,
    isAdmin: isAdmin(userId),
    karma: karma(userId),
    quirks: QUIRKS,
  };
}

route("GET", "/profile/me", (ctx) => me(ctx, requireUser(ctx)));
route("PATCH", "/profile", async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const user = findUser(userId)!;
  const visibility = (value: unknown, now: string) => {
    if (value === undefined) return now;
    if (!VISIBILITIES.includes(value as string)) throw new ApiError(400, "profile/bad-visibility");
    return value as string;
  };
  const settings = parseJson<Row>(user.settings, {});
  if (typeof body.language === "string") settings.language = body.language.slice(0, 10);
  if (body.screenshotsVisibility !== undefined) settings.screenshotsVisibility = visibility(body.screenshotsVisibility, "");
  if (body.screenshotCommentsPolicy !== undefined) {
    if (!COMMENT_POLICIES.includes(body.screenshotCommentsPolicy)) throw new ApiError(400, "profile/bad-visibility");
    settings.screenshotCommentsPolicy = body.screenshotCommentsPolicy;
  }
  if (typeof body.allowCloudGifts === "boolean") settings.allowCloudGifts = body.allowCloudGifts;
  const picture = body.profileImageUrl === undefined ? user.profile_image : storedImage(userId, body.profileImageUrl);
  const background = body.backgroundImageUrl === undefined ? user.background_image : storedImage(userId, body.backgroundImageUrl);
  db.run(
    "UPDATE users SET display_name = ?, bio = ?, profile_visibility = ?, souvenirs_visibility = ?, profile_image = ?, background_image = ?, settings = ? WHERE id = ?",
    body.displayName === undefined ? user.display_name : str(body.displayName, "profile/bad-display-name", 50),
    body.bio === undefined ? user.bio : sanitizeHtml(String(body.bio ?? "")).slice(0, 5000),
    visibility(body.profileVisibility, user.profile_visibility), visibility(body.souvenirsVisibility, user.souvenirs_visibility),
    picture, background, JSON.stringify(settings), userId,
  );
  for (const [before, now] of [[user.profile_image, picture], [user.background_image, background]]) {
    if (before !== now && before?.startsWith("file:")) await removeFile(before.slice(5));
  }
  return me(ctx, userId);
});
for (const [name, field, max] of [["profile-image", "profileImageUrl", 10 * MB], ["background-image", "backgroundImageUrl", 25 * MB]] as const) {
  route("POST", `/presigned-urls/${name}`, async (ctx) => {
    const body = await ctx.json();
    const { presignedUrl, url } = await reserveImage(ctx, requireUser(ctx), body.imageExt, body.imageLength, max);
    return { presignedUrl, [field]: url };
  });
}
route("GET", "/profile/storage", async (ctx) => ({ usedBytes: await usedBytes(requireUser(ctx)), quotaBytes: config.quotaBytes }));

// ---- other people

const SORTS: Record<string, string> = {
  playtime: "play_time + import_time DESC", playedRecently: "MAX(COALESCE(last_played, ''), COALESCE(import_last, '')) DESC",
  achievementCount: "(SELECT COUNT(*) FROM unlocks u WHERE u.user_id = library.user_id AND u.shop = library.shop AND u.object_id = library.object_id) DESC",
};
const VISIBLE = "user_id = ? AND concealed = 0 AND (hidden = 0 OR user_id = ?)";
const libraryCount = (userId: string, viewer: string | null) => db.get(`SELECT COUNT(*) AS n FROM library WHERE ${VISIBLE}`, userId, viewer)!.n as number;

export function friendCards(ctx: Ctx, viewer: string | null, ids: string[]) {
  return ids.map((id) => {
    const user = findUser(id)!;
    return { ...card(ctx.base, user), currentGame: currentGame(ctx.base, viewer, user), isOnline: isOnline(id) };
  });
}

route("GET", "/users/:id", async (ctx) => {
  const user = visibleUser(ctx.userId, ctx.params.id!);
  const open = canSeeProfile(ctx.userId, user);
  if (ctx.userId === user.id) giveBadges(user.id);
  const relation = ctx.userId && ctx.userId !== user.id ? friendship(ctx.userId, user.id) : undefined;
  const rows = (order: string) =>
    open ? db.all(`SELECT * FROM library WHERE ${VISIBLE} ORDER BY ${order} LIMIT 24`, user.id, ctx.userId) : [];
  const games = async (order: string) => userGames(ctx.base, user.id, await resolveRows(rows(order)));
  const friends = open ? friendIds(user.id) : [];
  return {
    ...card(ctx.base, user),
    username: user.username,
    bio: open ? user.bio : "",
    profileVisibility: user.profile_visibility,
    souvenirsVisibility: user.souvenirs_visibility,
    libraryGames: await games(SORTS.playtime!),
    recentGames: (await games(SORTS.playedRecently!)).filter((game) => game.lastTimePlayed),
    friends: friendCards(ctx, ctx.userId, friends.slice(0, 12)),
    totalFriends: friends.length,
    relation: relation ? { AId: relation.a, BId: relation.b, status: relation.status, createdAt: new Date(relation.created_at).toISOString() } : null,
    currentGame: currentGame(ctx.base, ctx.userId, user),
    hasActiveSubscription: true,
    canReceiveCloudGift: false,
    karma: karma(user.id),
    quirks: QUIRKS,
    ...(open ? badgesOf(user.id) : { badges: [], badgesDetails: [] }),
    hasCompletedWrapped2025: false,
  };
});
route("GET", "/users/:id/library", async (ctx) => {
  const user = openUser(ctx.userId, ctx.params.id!);
  const shops = list(ctx, "shop");
  // The catalog's ports are kept with the console games: `ports=only` or `ports=none` tells them apart
  const ports = { only: " AND object_id GLOB 'ext_*'", none: " AND object_id NOT GLOB 'ext_*'" }[ctx.query.get("ports") ?? ""] ?? "";
  const filter = (shops.length ? " AND shop IN (SELECT value FROM json_each(?))" : "") + ports;
  const args = [user.id, ctx.userId, ...(shops.length ? [JSON.stringify(shops)] : [])];
  const order = SORTS[ctx.query.get("sortBy") ?? ""] ?? SORTS.playtime;
  const page = db.all(`SELECT * FROM library WHERE ${VISIBLE}${filter} ORDER BY ${order}, id LIMIT ? OFFSET ?`, ...args, take(ctx, 12, 100), skip(ctx));
  const pinned = db.all(`SELECT * FROM library WHERE ${VISIBLE}${filter} AND pinned_at IS NOT NULL ORDER BY pinned_at DESC`, ...args);
  return {
    totalCount: db.get(`SELECT COUNT(*) AS n FROM library WHERE ${VISIBLE}${filter}`, ...args)!.n,
    library: userGames(ctx.base, user.id, await resolveRows(page)),
    pinnedGames: userGames(ctx.base, user.id, await resolveRows(pinned)),
  };
});
route("GET", "/users/:id/stats", async (ctx) => {
  const user = openUser(ctx.userId, ctx.params.id!);
  const games = userGames(ctx.base, user.id, db.all("SELECT * FROM library WHERE user_id = ?", user.id));
  const sum = (field: "playTimeInSeconds" | "achievementsPointsEarnedSum" | "unlockedAchievementCount") =>
    games.reduce((total, game) => total + game[field], 0);
  const others = db.all("SELECT user_id, SUM(play_time + import_time) AS time FROM library GROUP BY user_id");
  const time = sum("playTimeInSeconds");
  const above = others.filter((row) => row.time > time).length;
  return {
    libraryCount: libraryCount(user.id, ctx.userId),
    friendsCount: friendIds(user.id).length,
    totalPlayTimeInSeconds: { value: time, topPercentile: Math.max(1, Math.round((100 * (above + 1)) / Math.max(1, others.length))) },
    achievementsPointsEarnedSum: { value: sum("achievementsPointsEarnedSum"), topPercentile: 100 },
    unlockedAchievementSum: sum("unlockedAchievementCount"),
  };
});
route("GET", "/users/:id/friends", (ctx) => {
  const user = openUser(ctx.userId, ctx.params.id!);
  const ids = friendIds(user.id);
  return {
    totalFriends: ids.length, onlineFriends: ids.filter(isOnline).length,
    friends: friendCards(ctx, ctx.userId, ids.slice(skip(ctx), skip(ctx) + take(ctx, 12, 100))),
  };
});
route("GET", "/users/:id/reviews", (ctx) => reviewsOf(ctx, openUser(ctx.userId, ctx.params.id!).id));

const unlocks = (userId: string, shop: string, objectId: string) =>
  new Map(
    db.all("SELECT name, unlock_time FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId)
      .map((row) => [String(row.name).toUpperCase(), row.unlock_time as number]),
  );
const gameQuery = (ctx: Ctx) => ({
  shop: ctx.query.get("shop") ?? "steam", objectId: str(ctx.query.get("objectId"), "game/bad-object-id", 100), language: ctx.query.get("language"),
});

route("GET", "/users/:id/games/achievements", async (ctx) => {
  const user = openUser(ctx.userId, ctx.params.id!);
  const { shop, objectId, language } = gameQuery(ctx);
  const unlocked = unlocks(user.id, shop, objectId);
  return (await achievementsOf(shop, objectId, language))
    .map((entry) => ({ ...entry, unlocked: unlocked.has(entry.name.toUpperCase()), unlockTime: unlocked.get(entry.name.toUpperCase()) ?? null, imageUrl: null }))
    .sort((a, b) => (b.unlockTime ?? 0) - (a.unlockTime ?? 0));
});
route("GET", "/users/:id/games/achievements/compare", async (ctx) => {
  const owner = requireUser(ctx);
  const user = openUser(owner, ctx.params.id!);
  const { shop, objectId, language } = gameQuery(ctx);
  const [mine, theirs] = [unlocks(owner, shop, objectId), unlocks(user.id, shop, objectId)];
  const all = await achievementsOf(shop, objectId, language);
  const totals = (unlocked: Map<string, number>) => {
    const got = all.filter((entry) => unlocked.has(entry.name.toUpperCase()));
    return { totalAchievementCount: all.length, unlockedAchievementCount: got.length, achievementsPointsEarnedSum: got.reduce((sum, entry) => sum + entry.points, 0) };
  };
  const stat = (unlocked: Map<string, number>, name: string) => ({ unlocked: unlocked.has(name.toUpperCase()), unlockTime: unlocked.get(name.toUpperCase()) ?? null });
  return {
    achievementsPointsTotal: all.reduce((sum, entry) => sum + entry.points, 0),
    owner: totals(mine),
    target: { ...card(ctx.base, user), ...totals(theirs) },
    achievements: all.map((entry) => ({
      hidden: entry.hidden, icon: entry.icon, displayName: entry.displayName, description: entry.description, points: entry.points,
      globalUnlockPercentage: entry.globalUnlockPercentage, ownerStat: stat(mine, entry.name), targetStat: stat(theirs, entry.name),
    })),
  };
});

route("POST", "/users/:id/block", (ctx) => {
  const userId = requireUser(ctx);
  const target = findUser(ctx.params.id!);
  if (!target || target.id === userId) throw new ApiError(404, "user/not-found");
  db.tx(() => {
    db.run("INSERT OR IGNORE INTO blocks VALUES (?, ?)", userId, target.id);
    db.run("DELETE FROM friendships WHERE (a = ? AND b = ?) OR (a = ? AND b = ?)", userId, target.id, target.id, userId);
  });
  return {};
});
route("POST", "/users/:id/unblock", (ctx) => {
  db.run("DELETE FROM blocks WHERE user_id = ? AND blocked_id = ?", requireUser(ctx), ctx.params.id);
  return {};
});
route("GET", "/profile/blocks", (ctx) => {
  const rows = db.all("SELECT u.* FROM blocks b JOIN users u ON u.id = b.blocked_id WHERE b.user_id = ? ORDER BY u.display_name", requireUser(ctx));
  return { totalBlocks: rows.length, blocks: rows.slice(skip(ctx), skip(ctx) + take(ctx, 12, 100)).map((user) => card(ctx.base, user)) };
});
