// The boards: who played, collected or unlocked the most, over a week (from
// Monday, UTC) or since the beginning. All counted here from what the app
// already reports.

import { db, type Row } from "./db.ts";
import { friendIds } from "./people.ts";

export const DAY = 24 * 60 * 60 * 1000;
/** A day counts in a streak from 15 minutes of play. */
export const STREAK_SECONDS = 15 * 60;
export const METRICS = [
  { id: "playtime", valueType: "duration" }, { id: "games", valueType: "count" }, { id: "achievements", valueType: "count" },
  { id: "sessions", valueType: "count" }, { id: "streak", valueType: "days" }, { id: "souvenirs", valueType: "count" },
  { id: "reviews", valueType: "count" }, { id: "friends", valueType: "count" },
];
export const GAME_METRICS = METRICS.filter((metric) => ["playtime", "sessions", "souvenirs", "streak"].includes(metric.id));

export interface Period { start: number; end: number }
export interface Game { shop: string; objectId: string }
export interface Place { userId: string; value: number; rank: number }

export function week(at = Date.now(), ago = 0): Period {
  const day = Math.floor(at / DAY);
  // Day 0 (1970-01-01) was a Thursday
  const start = (day - ((day + 3) % 7) - 7 * ago) * DAY;
  return { start, end: start + 7 * DAY };
}
export const dayName = (at: number) => new Date(at).toISOString().slice(0, 10);
const dayNumber = (day: string) => Math.floor(Date.parse(day) / DAY);

/** Runs of days in a row. `current` is 0 once a whole day went by without playing. */
export function streaks(days: string[], now = Date.now()) {
  let best = 0;
  let run = 0;
  let previous = NaN;
  let bestDay = "";
  for (const day of [...new Set(days)].sort()) {
    const number = dayNumber(day);
    run = number === previous + 1 ? run + 1 : 1;
    previous = number;
    if (run > best) [best, bestDay] = [run, day];
  }
  return { best, bestDay, current: previous >= Math.floor(now / DAY) - 1 ? run : 0 };
}

const HIDDEN = "EXISTS (SELECT 1 FROM library l WHERE l.user_id = x.user_id AND l.shop = x.shop AND l.object_id = x.object_id AND (l.hidden OR l.concealed))";

/** Each account's value on a board, zeros left out. */
function values(metric: string, period: Period | null, game: Game | null): Map<string, number> {
  const from = period ? period.start : 0;
  const to = period ? period.end : Number.MAX_SAFE_INTEGER;
  const days: [string, string] = [period ? dayName(from) : "", period ? dayName(to) : "~"];
  const one = game ? " AND x.shop = ? AND x.object_id = ?" : "";
  const args = game ? [game.shop, game.objectId] : [];
  const read = (sql: string, ...given: any[]) => new Map(db.all(sql, ...given).filter((row) => row.n > 0).map((row) => [row.user_id as string, row.n as number]));
  switch (metric) {
    case "playtime":
      if (!period) return read(`SELECT user_id, SUM(play_time + import_time) AS n FROM library x WHERE NOT (hidden OR concealed)${one} GROUP BY user_id`, ...args);
      return read(`SELECT user_id, SUM(seconds) AS n FROM play_days x WHERE day >= ? AND day < ?${one} AND NOT ${HIDDEN} GROUP BY user_id`, ...days, ...args);
    case "games":
      return read(`SELECT user_id, COUNT(DISTINCT shop || ':' || object_id) AS n FROM play_days x WHERE day >= ? AND day < ? AND NOT ${HIDDEN} GROUP BY user_id`, ...days);
    case "sessions":
      return read(`SELECT user_id, SUM(sessions) AS n FROM play_days x WHERE day >= ? AND day < ?${one} AND NOT ${HIDDEN} GROUP BY user_id`, ...days, ...args);
    case "achievements":
      return read(`SELECT user_id, COUNT(*) AS n FROM unlocks x WHERE unlock_time >= ? AND unlock_time < ?${one} AND NOT ${HIDDEN} GROUP BY user_id`, from, to, ...args);
    case "souvenirs":
      return read(`SELECT user_id, COUNT(*) AS n FROM souvenirs x WHERE created_at >= ? AND created_at < ?${one} AND NOT ${HIDDEN} GROUP BY user_id`, from, to, ...args);
    case "reviews":
      return read("SELECT r.user_id, SUM(v.vote) AS n FROM review_votes v JOIN reviews r ON r.id = v.review_id WHERE v.user_id <> r.user_id AND v.created_at >= ? AND v.created_at < ? GROUP BY r.user_id", from, to);
    case "friends":
      return read("SELECT user_id, COUNT(*) AS n FROM (SELECT a AS user_id FROM friendships WHERE status = 'ACCEPTED' UNION ALL SELECT b FROM friendships WHERE status = 'ACCEPTED') GROUP BY user_id");
    case "streak": {
      const rows = db.all(`SELECT user_id, day FROM play_days x WHERE NOT ${HIDDEN}${one} GROUP BY user_id, day HAVING SUM(seconds) >= ${STREAK_SECONDS}`, ...args);
      const played = new Map<string, string[]>();
      for (const row of rows) played.set(row.user_id, [...(played.get(row.user_id) ?? []), row.day]);
      return new Map([...played].map(([userId, list]) => [userId, period ? streaks(list).current : streaks(list).best] as [string, number]).filter(([, days]) => days > 0));
    }
    default:
      return new Map();
  }
}

// The page asks for every board at once, then again for each game
const KEPT_MS = 10_000;
const kept = new Map<string, { at: number; values: Map<string, number> }>();
function cachedValues(metric: string, period: Period | null, game: Game | null) {
  const key = JSON.stringify([metric, period, game]);
  const found = kept.get(key);
  if (found && Date.now() - found.at < KEPT_MS) return found.values;
  if (kept.size > 500) kept.clear();
  const fresh = { at: Date.now(), values: values(metric, period, game) };
  kept.set(key, fresh);
  return fresh.values;
}
export const forgetBoards = () => kept.clear();

/** Who may stand on a board: the viewer, their friends, and people with a public profile. */
export function contestants(viewer: string | null, scope: string): Set<string> {
  const friends = viewer ? friendIds(viewer) : [];
  const blocked = viewer
    ? db.all("SELECT user_id AS id FROM blocks WHERE blocked_id = ? UNION SELECT blocked_id FROM blocks WHERE user_id = ?", viewer, viewer).map((row) => row.id as string)
    : [];
  const open = db.all("SELECT id, profile_visibility FROM users").filter((user: Row) =>
    user.id === viewer || (friends.includes(user.id) ? user.profile_visibility !== "PRIVATE" : scope === "global" && user.profile_visibility === "PUBLIC"));
  return new Set(open.map((user) => user.id as string).filter((id) => !blocked.includes(id)));
}

export function ranking(metric: string, period: Period | null, game: Game | null, who: Set<string>): Place[] {
  return [...cachedValues(metric, period, game)]
    .filter(([userId]) => who.has(userId))
    .sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))
    .map(([userId, value], index) => ({ userId, value, rank: index + 1 }));
}
