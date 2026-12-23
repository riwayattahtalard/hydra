// Marelle's look back at a month or a year: how long, how often, on what.
// Counted from the days the app already reports.

import { requireUser } from "../auth.ts";
import { db } from "../db.ts";
import { ApiError, route } from "../http.ts";
import { STREAK_SECONDS, streaks } from "../leaderboards.ts";
import { ensureGames, gameAssets } from "../library.ts";
import { nowIso } from "../util.ts";

const TOP = 10;
const two = (number: number) => String(number).padStart(2, "0");
/** Not the games kept out of sight in the library. */
const SEEN = "NOT EXISTS (SELECT 1 FROM library c WHERE c.user_id = p.user_id AND c.shop = p.shop AND c.object_id = p.object_id AND c.concealed = 1)";

/** `month` 0: the whole year. The days are text, so a period is a prefix. */
export function period(year: number, month: number) {
  const prefix = month ? `${year}-${two(month)}` : `${year}`;
  const [start, end] = month
    ? [Date.UTC(year, month - 1, 1), Date.UTC(year, month, 1)]
    : [Date.UTC(year, 0, 1), Date.UTC(year + 1, 0, 1)];
  return { from: `${prefix}-`, to: `${prefix}-~`, start, end };
}

export async function bilan(userId: string, year: number, month: number) {
  const { from, to, start, end } = period(year, month);
  const inside = `FROM play_days p WHERE p.user_id = ? AND p.day > ? AND p.day < ? AND ${SEEN}`;
  const days = db.all(`SELECT p.day, SUM(p.seconds) AS seconds ${inside} GROUP BY p.day HAVING SUM(p.seconds) > 0 ORDER BY p.day`, userId, from, to);
  const games = db.all(
    `SELECT p.shop, p.object_id, SUM(p.seconds) AS seconds, SUM(p.sessions) AS sessions, COUNT(*) AS days ${inside} GROUP BY p.shop, p.object_id HAVING SUM(p.seconds) > 0 ORDER BY SUM(p.seconds) DESC`,
    userId, from, to,
  );
  const top = games.slice(0, TOP);
  const finished = db.all(
    "SELECT shop, object_id FROM library WHERE user_id = ? AND concealed = 0 AND play_status = 'finished' AND play_status_at >= ? AND play_status_at < ? ORDER BY play_status_at",
    userId, new Date(start).toISOString(), new Date(end).toISOString(),
  );
  await ensureGames([...top, ...finished].map((row) => ({ shop: row.shop, objectId: row.object_id })));
  const named = (shop: string, objectId: string) => {
    const kept = db.get("SELECT title FROM library WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId)?.title;
    const { title, coverImageUrl, libraryHeroImageUrl } = gameAssets(shop, objectId, kept);
    return { shop, objectId, title, coverImageUrl, heroImageUrl: libraryHeroImageUrl };
  };
  // A bar a day for a month, a bar a month for a year
  const bars = Array.from({ length: month ? new Date(end - 1).getUTCDate() : 12 }, () => 0);
  for (const row of days) bars[Number(row.day.slice(...(month ? [8, 10] : [5, 7]))) - 1]! += row.seconds;
  const longest = days.reduce((best, row) => (row.seconds > best.seconds ? row : best), { day: null, seconds: 0 } as any);
  const first = db.get("SELECT MIN(day) AS day FROM play_days WHERE user_id = ? AND seconds > 0", userId)?.day as string | null;
  return {
    year, month: month || null, firstDay: first ?? null,
    seconds: days.reduce((sum, row) => sum + row.seconds, 0),
    days: days.length, games: games.length,
    sessions: games.reduce((sum, row) => sum + row.sessions, 0),
    streak: streaks(days.filter((row) => row.seconds >= STREAK_SECONDS).map((row) => row.day)).best,
    achievements: db.get("SELECT COUNT(*) AS n FROM unlocks WHERE user_id = ? AND unlock_time >= ? AND unlock_time < ?", userId, start, end)!.n as number,
    longestDay: longest.day ? { day: longest.day, seconds: longest.seconds } : null,
    bars,
    top: top.map((row) => ({ ...named(row.shop, row.object_id), seconds: row.seconds, sessions: row.sessions, days: row.days })),
    finished: finished.map((row) => named(row.shop, row.object_id)),
  };
}

route("GET", "/profile/bilan", (ctx) => {
  const userId = requireUser(ctx);
  const [now, nowMonth] = nowIso().split("-").map(Number) as [number, number];
  const year = Number(ctx.query.get("year") ?? now);
  const month = Number(ctx.query.get("month") ?? 0);
  if (!Number.isInteger(year) || year < 2000 || year > now || !Number.isInteger(month) || month < 0 || month > 12 || (year === now && month > nowMonth)) {
    throw new ApiError(400, "request/bad-period");
  }
  return bilan(userId, year, month);
});
