import { requireUser } from "../auth.ts";
import { db } from "../db.ts";
import { ApiError, route, take, type Ctx } from "../http.ts";
import { contestants, DAY, dayName, GAME_METRICS, METRICS, ranking, STREAK_SECONDS, streaks, week, type Game, type Place } from "../leaderboards.ts";
import { ensureGames, gameAssets } from "../library.ts";
import { card, findUser, friendIds, canSeeProfile } from "../people.ts";
import { isOnline } from "../realtime.ts";

const TOP = 100;
const scopeOf = (ctx: Ctx) => (ctx.query.get("scope") === "friends" ? "friends" : "global");
const listed = (metrics: typeof METRICS) => metrics.map((metric) => ({ ...metric, label: metric.id }));

route("GET", "/leaderboards/metrics", (ctx) => ({ metrics: listed(ctx.query.get("scope") === "game" ? GAME_METRICS : METRICS) }));

const entry = (ctx: Ctx, place: Place) => ({ rank: place.rank, value: place.value, user: card(ctx.base, findUser(place.userId)!) });

/** A place with who stands around it, and the last place of the top 100 when it is below. */
function around(ctx: Ctx, places: Place[], own: Place, neighbors: number) {
  const cut = own.rank > TOP ? places[TOP - 1] : undefined;
  return {
    neighbors: places.slice(Math.max(0, own.rank - 1 - neighbors), own.rank + neighbors).filter((place) => place !== own).map((place) => entry(ctx, place)),
    ...(cut ? { toTop: { rank: cut.rank, value: cut.value } } : {}),
  };
}

function board(ctx: Ctx, metric: string, game: Game | null, who: Set<string>) {
  const range = ctx.query.get("window") ?? ctx.query.get("range") ?? "week";
  const period = range === "all" ? null : week();
  const places = ranking(metric, period, game, who);
  const own = places.find((place) => place.userId === ctx.userId);
  const neighbors = Math.min(10, Math.max(0, Math.trunc(Number(ctx.query.get("neighbors")) || 0)));
  return {
    entries: places.slice(0, take(ctx, 20, TOP)).map((place) => entry(ctx, place)),
    viewer: own ? { rank: own.rank, value: own.value, ...around(ctx, places, own, neighbors) } : null,
    total: places.length,
    weekStart: period ? new Date(period.start).toISOString() : null,
    weekEnd: period ? new Date(period.end).toISOString() : null,
  };
}
const known = (metrics: typeof METRICS, id: string) => {
  if (!metrics.some((metric) => metric.id === id)) throw new ApiError(404, "leaderboard/not-found");
  return id;
};

route("GET", "/leaderboards", (ctx) => {
  const who = contestants(requireUser(ctx), scopeOf(ctx));
  return { metrics: listed(METRICS), boards: Object.fromEntries(METRICS.map(({ id }) => [id, board(ctx, id, null, who)])) };
});
route("GET", "/leaderboards/me/games", async (ctx) => {
  const userId = requireUser(ctx);
  const who = contestants(userId, scopeOf(ctx));
  const now = week();
  const rows = db.all("SELECT shop, object_id, SUM(seconds) AS n FROM play_days WHERE user_id = ? AND day >= ? GROUP BY shop, object_id HAVING n > 0 ORDER BY n DESC LIMIT 50", userId, dayName(now.start));
  await ensureGames(rows.map((row) => ({ shop: row.shop, objectId: row.object_id })));
  const games = [];
  for (const row of rows) {
    const game = { shop: row.shop as string, objectId: row.object_id as string };
    const places = ranking("playtime", now, game, who);
    const own = places.find((place) => place.userId === userId);
    if (!own) continue;
    const title = db.get("SELECT title FROM library WHERE user_id = ? AND shop = ? AND object_id = ?", userId, game.shop, game.objectId)?.title;
    const assets = gameAssets(game.shop, game.objectId, title);
    games.push({
      ...game, title: assets.title, coverImageUrl: assets.coverImageUrl, heroImageUrl: assets.libraryHeroImageUrl, rank: own.rank, value: own.value, total: places.length,
      previousRank: ranking("playtime", week(Date.now(), 1), game, who).find((place) => place.userId === userId)?.rank ?? null,
      leader: card(ctx.base, findUser(places[0]!.userId)!), ...around(ctx, places, own, 1),
    });
  }
  return { games };
});
route("GET", "/leaderboards/:metric", (ctx) => board(ctx, known(METRICS, ctx.params.metric!), null, contestants(requireUser(ctx), scopeOf(ctx))));
route("GET", "/games/:shop/:objectId/leaderboards/:metric", (ctx) => {
  const { shop, objectId, metric } = ctx.params as Record<"shop" | "objectId" | "metric", string>;
  return board(ctx, known(GAME_METRICS, metric), { shop, objectId }, contestants(ctx.userId, ctx.userId ? scopeOf(ctx) : "global"));
});

// ---- the statistics tab

const streakDays = (userId: string) =>
  db.all(`SELECT day FROM play_days WHERE user_id = ? GROUP BY day HAVING SUM(seconds) >= ${STREAK_SECONDS}`, userId).map((row) => row.day as string);

route("GET", "/users/me/play-activity", (ctx) => {
  const userId = requireUser(ctx);
  const weeks = Number(ctx.query.get("weeks") ?? 26);
  if (!Number.isInteger(weeks) || weeks < 1 || weeks > 60) throw new ApiError(400, "request/bad-weeks");
  const rows = db.all(
    `SELECT p.*, l.title FROM play_days p LEFT JOIN library l ON l.user_id = p.user_id AND l.shop = p.shop AND l.object_id = p.object_id
     WHERE p.user_id = ? AND p.day >= ? AND p.seconds > 0 ORDER BY p.day, p.seconds DESC`, userId, dayName(Date.now() - weeks * 7 * DAY),
  );
  const days = new Map<string, { date: string; seconds: number; games: string[] }>();
  for (const row of rows) {
    const day = days.get(row.day) ?? { date: row.day as string, seconds: 0, games: [] };
    day.seconds += row.seconds;
    day.games.push(gameAssets(row.shop, row.object_id, row.title).title);
    days.set(row.day, day);
  }
  const counted = streakDays(userId);
  const { current, best } = streaks(counted);
  return { currentStreak: current, bestStreak: best, playedToday: counted.includes(dayName(Date.now())), days: [...days.values()] };
});
route("GET", "/users/me/friends/streaks", (ctx) => {
  const userId = requireUser(ctx);
  const today = dayName(Date.now());
  return {
    friends: friendIds(userId).map((id) => findUser(id)!).filter((user) => canSeeProfile(userId, user)).map((user) => {
      const days = streakDays(user.id);
      const { current, best } = streaks(days);
      return { user: card(ctx.base, user), days: current, bestDays: best, active: days.includes(today), online: isOnline(user.id) };
    }).filter((friend) => friend.days >= 2),
  };
});

const RECORDS = [3, 7, 30, 100, 365];
route("GET", "/users/me/leaderboard-badges", (ctx) => {
  const userId = requireUser(ctx);
  const everyone = contestants(userId, "global");
  const friends = contestants(userId, "friends");
  const badges: object[] = [];
  const counted = streakDays(userId);
  const { best } = streaks(counted);
  for (const days of RECORDS) {
    const earned = best >= days;
    // The day the run first reached that length
    const reached = earned ? counted.sort().find((_, index) => streaks(counted.slice(0, index + 1)).best >= days) : null;
    badges.push({ id: `streak-${days}`, kind: "streak_record", tier: "streak", metric: "streak", scope: "global", value: days, earnedAt: reached ? `${reached}T00:00:00.000Z` : null, progress: { current: Math.min(best, days), target: days } });
    if (!earned) break;
  }
  for (let ago = 1; ago <= 26 && badges.length < 40; ago++) {
    const period = week(Date.now(), ago);
    const end = new Date(period.end).toISOString();
    const place = ranking("playtime", period, null, friends).find((entry) => entry.userId === userId);
    const against = ranking("playtime", period, null, friends).length;
    if (place && against > 1 && place.rank <= 3) {
      badges.push({ id: `friends-${dayName(period.start)}`, kind: "friends_podium", tier: ["gold", "silver", "bronze"][place.rank - 1], metric: "playtime", scope: "friends", value: place.rank, week: weekNumber(period.start), currentRank: place.rank, earnedAt: end });
    }
    for (const row of db.all("SELECT shop, object_id FROM play_days WHERE user_id = ? AND day >= ? AND day < ? GROUP BY shop, object_id HAVING SUM(seconds) > 0", userId, dayName(period.start), dayName(period.end))) {
      const places = ranking("playtime", period, { shop: row.shop, objectId: row.object_id }, everyone);
      if (places.length < 2 || places[0]!.userId !== userId) continue;
      const { title, coverImageUrl } = gameAssets(row.shop, row.object_id, null);
      badges.push({ id: `leader-${dayName(period.start)}-${row.shop}-${row.object_id}`, kind: "weekly_leader", tier: "gold", metric: "playtime", scope: "global", gameTitle: title, coverImageUrl, value: places[0]!.value, week: weekNumber(period.start), currentRank: 1, earnedAt: end });
    }
  }
  return { earned: badges.filter((badge: any) => badge.earnedAt).length, total: badges.length, badges };
});

/** The ISO week of the year. */
function weekNumber(monday: number) {
  const thursday = new Date(monday + 3 * DAY);
  return 1 + Math.floor((thursday.getTime() - Date.UTC(thursday.getUTCFullYear(), 0, 1)) / (7 * DAY));
}
