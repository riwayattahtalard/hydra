import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { account, call, ok } from "./setup.ts";

test("a library: add, play, organise, remove", async () => {
  const user = await account("erin");
  const row = await ok(user, "POST", "/profile/games", { objectId: "400", shop: "steam", playTimeInMilliseconds: 60_000, lastTimePlayed: null });
  assert.equal(row.title, "Portal");
  assert.equal(row.playTimeInSeconds, 60);
  assert.deepEqual(row.executables.windows, [{ exe: "hl2.exe", folder: null }]);
  await ok(user, "POST", "/profile/games/batch", [
    { objectId: "620", shop: "steam", playTimeInMilliseconds: 0, lastTimePlayed: null, isFavorite: true, isPinned: false },
    { objectId: "7", shop: "launchbox", playTimeInMilliseconds: 5000, lastTimePlayed: null, isFavorite: false, isPinned: true },
  ]);
  // Sent twice, a game keeps its longest time
  await ok(user, "POST", "/profile/games", { objectId: "400", shop: "steam", playTimeInMilliseconds: 1000, lastTimePlayed: null });

  const all = await ok(user, "GET", "/profile/games?updatedSince=1970-01-01T00:00:00.000Z&take=1");
  assert.equal(all.total, 2);
  const next = await ok(user, "GET", `/profile/games?updatedSince=1970-01-01T00:00:00.000Z&take=1&cursor=${all.nextCursor}`);
  assert.equal(next.nextCursor, null);
  assert.deepEqual([all.games[0].objectId, next.games[0].objectId].sort(), ["400", "620"]);
  assert.equal((await ok(user, "GET", "/profile/games?shop=launchbox&take=100&skip=0"))[0].platform, "Sony Playstation 2");

  const now = new Date().toISOString();
  const played = await ok(user, "PUT", "/profile/games/steam/400", { playTimeDeltaInSeconds: 180, lastTimePlayed: now });
  assert.equal(played.playTimeInSeconds, 240);
  assert.equal(played.lastTimePlayed, now);
  assert.equal((await ok(user, "PUT", "/profile/games/steam/400/playtime", { playTimeInSeconds: 9999 })).hasManuallyUpdatedPlaytime, true);

  assert.ok((await ok(user, "PUT", "/profile/games/steam/400/pin")).pinnedDate);
  assert.deepEqual(await ok(user, "PUT", "/profile/games/steam/400/hide"), { isHiddenFromOthers: true, isConcealed: false });
  assert.equal((await ok(user, "GET", "/profile/games")).length, 1);
  assert.equal((await ok(user, "GET", "/profile/games/hidden"))[0].objectId, "400");
  await ok(user, "DELETE", "/profile/games/steam/400/hide");

  await ok(user, "DELETE", `/profile/games/${row.id}`);
  assert.deepEqual((await call(user, "GET", "/profile/games/steam/400")).body.message, "game/not-found");
  assert.equal((await call(null, "GET", "/profile/games")).status, 401);
});

test("a game's status: the latest choice wins", async () => {
  const user = await account("status");
  await ok(user, "POST", "/profile/games", { objectId: "400", shop: "steam" });
  const get = async () => (await ok(user, "GET", "/profile/games/steam/400")).playStatus;
  assert.equal(await get(), null);
  await ok(user, "PUT", "/profile/games/steam/400/status", { status: "playing", at: "2026-02-01T00:00:00.000Z" });
  await ok(user, "PUT", "/profile/games/steam/400/status", { status: "todo", at: "2026-01-01T00:00:00.000Z" });
  assert.equal(await get(), "playing");
  await ok(user, "POST", "/profile/games", { objectId: "400", shop: "steam", playStatus: "finished", playStatusAt: "2026-03-01T00:00:00.000Z" });
  assert.equal(await get(), "finished");
  await ok(user, "PUT", "/profile/games/steam/400/status", { status: "none" });
  assert.equal(await get(), "none");
  assert.equal((await call(user, "PUT", "/profile/games/steam/400/status", { status: "burnt" })).body.message, "game/bad-status");
  assert.equal((await call(user, "PUT", "/profile/games/steam/620/status", { status: "todo" })).status, 404);
});

test("collections keep their names apart and their order", async () => {
  const user = await account("frank");
  await ok(user, "POST", "/profile/games/batch", [{ objectId: "400", shop: "steam" }, { objectId: "620", shop: "steam" }]);
  const { id } = await ok(user, "POST", "/profile/games/collections", { name: "Best" });
  assert.equal((await call(user, "POST", "/profile/games/collections", { name: "best" })).body.message, "game/collection-name-already-in-use");
  assert.equal((await call(user, "POST", "/profile/games/collections", { name: " " })).body.message, "game/collection-name-required");
  for (const game of ["400", "620"]) await ok(user, "PUT", `/profile/games/steam/${game}/collection`, { collectionIds: [id] });
  await ok(user, "PUT", `/profile/games/collections/${id}/order`, { games: [{ shop: "steam", objectId: "620" }, { shop: "steam", objectId: "400" }] });
  const row = await ok(user, "GET", "/profile/games/steam/400");
  assert.deepEqual([row.collectionIds, row.collectionPositions], [[id], { [id]: 1 }]);
  assert.equal((await ok(user, "GET", "/profile/games/collections"))[0].gamesCount, 2);
  const other = await account("grace");
  assert.equal((await call(other, "PUT", `/profile/games/collections/${id}`, { name: "Mine" })).status, 404);
  await ok(user, "DELETE", `/profile/games/collections/${id}`);
  assert.deepEqual((await ok(user, "GET", "/profile/games/steam/400")).collectionIds, []);
});

test("achievements keep the first unlock, count points and compare", async () => {
  const [one, two] = [await account("heidi"), await account("ivan")];
  const row = await ok(one, "POST", "/profile/games", { objectId: "400", shop: "steam" });
  await ok(one, "PUT", "/profile/games/achievements", { id: row.id, achievements: [{ name: "FIRST", unlockTime: 2_000_000 }] });
  const answer = await ok(one, "PUT", "/profile/games/achievements", { id: row.id, achievements: [{ name: "first", unlockTime: 9_000_000 }, { name: "RARE", unlockTime: 3_000_000 }] });
  assert.deepEqual(answer.achievements, [{ name: "FIRST", unlockTime: 2_000_000 }, { name: "RARE", unlockTime: 3_000_000 }]);
  const after = await ok(one, "GET", "/profile/games/steam/400");
  assert.deepEqual([after.achievementCount, after.unlockedAchievementCount, after.achievementsPointsEarnedSum], [2, 2, 90]);
  const compared = await ok(two, "GET", `/users/${one.id}/games/achievements/compare?shop=steam&objectId=400&language=en`);
  assert.deepEqual([compared.owner.unlockedAchievementCount, compared.target.unlockedAchievementCount, compared.achievementsPointsTotal], [0, 2, 90]);
  assert.equal((await ok(null, "GET", "/games/steam/400/achievements?language=en")).length, 2);
  assert.equal((await call(two, "PUT", "/profile/games/achievements", { id: row.id, achievements: [] })).status, 404);
});
