import { account, db, ok, call, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { DAY, dayName, forgetBoards, streaks, week } from "../src/leaderboards.ts";

const [ana, ben, eve] = [await account("ana"), await account("ben"), await account("eve")];
await ok(ana, "POST", "/profile/friend-requests", { friendCode: ben.id });
await ok(ben, "PATCH", `/profile/friend-requests/${ana.id}`, { requestState: "ACCEPTED" });
const play = (who: Account, objectId: string, seconds: number, at = Date.now()) =>
  ok(who, "PUT", `/profile/games/steam/${objectId}`, { playTimeDeltaInSeconds: seconds, lastTimePlayed: new Date(at).toISOString() });
const ranks = (board: any) => board.entries.map((entry: any) => [entry.rank, entry.user.displayName, entry.value]);
const read = (who: Account | null, path: string) => (forgetBoards(), ok(who, "GET", path));

test("weeks start on Monday and streaks count days in a row", () => {
  const { start, end } = week(Date.parse("2026-12-23T10:00:00Z"));
  assert.deepEqual([dayName(start), dayName(end)], ["2026-12-21", "2026-12-28"]);
  assert.equal(dayName(week(Date.parse("2026-12-21T00:00:00Z")).start), "2026-12-21");
  const now = Date.parse("2026-12-23T10:00:00Z");
  assert.deepEqual(streaks(["2026-12-20", "2026-12-21", "2026-12-22", "2026-12-01"], now), { best: 3, bestDay: "2026-12-22", current: 3 });
  assert.equal(streaks(["2026-12-20", "2026-12-21"], now).current, 0);
  assert.deepEqual(streaks([]), { best: 0, bestDay: "", current: 0 });
});

test("boards: this week, since the beginning, friends, one game", async () => {
  await play(ana, "620", 3600);
  await play(ben, "620", 7200);
  await play(eve, "400", 1800);
  await play(ana, "400", 600);
  await play(ana, "10", 900, week().start - DAY);
  assert.deepEqual(ranks(await read(ana, "/leaderboards/playtime?window=week&scope=global&take=20")), [[1, "ben", 7200], [2, "ana", 4200], [3, "eve", 1800]]);
  const all = await read(ana, "/leaderboards/playtime?window=all&scope=friends&neighbors=1");
  assert.deepEqual([ranks(all), all.viewer.rank, all.viewer.neighbors.length, all.total, all.weekStart], [[[1, "ben", 7200], [2, "ana", 5100]], 2, 1, 2, null]);
  assert.deepEqual(ranks(await read(null, "/games/steam/620/leaderboards/playtime?window=week")), [[1, "ben", 7200], [2, "ana", 3600]]);
  const sessions = await read(ana, "/leaderboards/sessions?window=week");
  assert.deepEqual(ranks(sessions)[0], [1, "ana", 2]);
  const together = await read(ana, "/leaderboards?window=week&scope=global");
  assert.deepEqual(Object.keys(together.boards).sort(), together.metrics.map((metric: any) => metric.id).sort());
  assert.equal(together.boards.games.entries[0].value, 2);
  const mine = await read(ana, "/leaderboards/me/games");
  assert.deepEqual(mine.games.map((game: any) => [game.title, game.rank, game.total, game.leader.displayName]), [["Portal 2", 2, 2, "ben"], ["Portal", 2, 2, "eve"]]);
  assert.equal((await call(ana, "GET", "/leaderboards/nope")).status, 404);
  assert.equal((await call(null, "GET", "/leaderboards/playtime")).status, 401);
});

test("private profiles, blocked people and hidden games stay off the boards", async () => {
  await ok(eve, "PATCH", "/profile", { profileVisibility: "PRIVATE" });
  assert.equal((await read(ana, "/leaderboards/playtime?window=week")).total, 2);
  assert.equal((await read(eve, "/leaderboards/playtime?window=week")).viewer.rank, 3, "one still sees one's own place");
  await ok(ana, "PUT", "/profile/games/steam/620/hide");
  assert.deepEqual(ranks(await read(ben, "/leaderboards/playtime?window=week")), [[1, "ben", 7200], [2, "ana", 600]]);
  await ok(ana, "DELETE", "/profile/games/steam/620/hide");
  await ok(ben, "POST", `/users/${ana.id}/block`);
  assert.deepEqual(ranks(await read(ana, "/leaderboards/playtime?window=week")), [[1, "ana", 4200]]);
  await ok(ben, "POST", `/users/${ana.id}/unblock`);
});

test("activity, streaks and places won", async () => {
  await ok(ana, "POST", "/profile/friend-requests", { friendCode: ben.id });
  await ok(ben, "PATCH", `/profile/friend-requests/${ana.id}`, { requestState: "ACCEPTED" });
  const add = (who: Account, ago: number, seconds: number) =>
    db.run("INSERT OR REPLACE INTO play_days (user_id, day, shop, object_id, seconds) VALUES (?, ?, 'steam', '10', ?)", who.id, dayName(Date.now() - ago * DAY), seconds);
  for (let ago = 1; ago <= 9; ago++) add(ana, ago, 3000);
  for (let ago = 1; ago <= 9; ago++) add(ben, ago, 1000);
  forgetBoards();
  const activity = await ok(ana, "GET", "/users/me/play-activity?weeks=26");
  assert.deepEqual([activity.currentStreak, activity.bestStreak, activity.playedToday, activity.days.length], [10, 10, true, 10]);
  assert.deepEqual(activity.days.at(-1).games.sort(), ["Portal", "Portal 2"]);
  assert.deepEqual((await ok(ana, "GET", "/users/me/friends/streaks")).friends.map((friend: any) => [friend.user.displayName, friend.days, friend.active]), [["ben", 10, true]]);
  const { badges, earned } = await ok(ana, "GET", "/users/me/leaderboard-badges");
  const kinds = (kind: string) => badges.filter((badge: any) => badge.kind === kind);
  assert.deepEqual(kinds("streak_record").map((badge: any) => [badge.value, badge.earnedAt !== null]), [[3, true], [7, true], [30, false]]);
  assert.ok(kinds("friends_podium").some((badge: any) => badge.tier === "gold"));
  assert.ok(kinds("weekly_leader").some((badge: any) => badge.gameTitle === "Counter-Strike"));
  assert.equal(earned, badges.length - 1);
});
