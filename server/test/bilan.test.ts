import { account, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";

const day = (userId: string, name: string, objectId: string, seconds: number, sessions = 1) =>
  db.run("INSERT INTO play_days (user_id, day, shop, object_id, seconds, sessions) VALUES (?, ?, 'steam', ?, ?, ?)", userId, name, objectId, seconds, sessions);

test("a look back at a year and at a month", async () => {
  const user = await account("bilan");
  for (const objectId of ["400", "620"]) await ok(user, "POST", "/profile/games", { shop: "steam", objectId });
  day(user.id, "2024-12-31", "400", 9000);
  day(user.id, "2025-01-01", "400", 1000);
  day(user.id, "2025-03-09", "620", 3600, 2);
  day(user.id, "2025-03-10", "620", 7200);
  day(user.id, "2025-03-10", "400", 1800);
  day(user.id, "2025-12-31", "620", 600);
  await ok(user, "PUT", "/profile/games/steam/620/status", { status: "finished", at: "2025-03-31T20:00:00.000Z" });

  const year = await ok(user, "GET", "/profile/bilan?year=2025");
  assert.deepEqual([year.seconds, year.days, year.games, year.sessions, year.streak, year.month], [14200, 4, 2, 6, 2, null]);
  assert.deepEqual(year.bars, [1000, 0, 12600, 0, 0, 0, 0, 0, 0, 0, 0, 600]);
  assert.deepEqual(year.top.map((game: any) => [game.title, game.seconds, game.days]), [["Portal 2", 11400, 3], ["Portal", 2800, 2]]);
  assert.deepEqual([year.longestDay, year.firstDay], [{ day: "2025-03-10", seconds: 9000 }, "2024-12-31"]);
  assert.deepEqual(year.finished.map((game: any) => game.title), ["Portal 2"]);

  const march = await ok(user, "GET", "/profile/bilan?year=2025&month=3");
  assert.deepEqual([march.seconds, march.bars.length, march.bars[8], march.bars[9]], [12600, 31, 3600, 9000]);
  assert.equal((await ok(user, "GET", "/profile/bilan?year=2025&month=4")).finished.length, 0);
  assert.equal((await ok(user, "GET", "/profile/bilan?year=2024&month=2")).bars.length, 29);

  // A game kept out of sight stays out of it
  await ok(user, "PUT", "/profile/games/steam/400/conceal");
  assert.deepEqual((await ok(user, "GET", "/profile/bilan?year=2025")).top.map((game: any) => game.title), ["Portal 2"]);
  assert.equal((await call(user, "GET", "/profile/bilan?year=2025&month=13")).status, 400);
  assert.equal((await call(user, "GET", "/profile/bilan?year=2999")).status, 400);
  assert.equal((await call(null, "GET", "/profile/bilan")).status, 401);
});
