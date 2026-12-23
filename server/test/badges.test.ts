import { account, base, call, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";

const [ana, eve] = [await account("ana"), await account("eve")];
const notes = async () => (await ok(ana, "GET", "/profile/notifications?take=50")).notifications.filter((note: any) => note.type === "BADGE_RECEIVED").map((note: any) => note.variables.badgeName);

test("the catalogue, in French or English, with its pictures", async () => {
  const [fr, en] = [await ok(null, "GET", "/badges?locale=fr"), await ok(null, "GET", "/badges?locale=de")];
  assert.deepEqual([fr[0].title, en[0].title, fr.length], ["Première case", "First square", en.length]);
  assert.equal(new Set(fr.map((badge: any) => badge.name)).size, fr.length);
  for (const { badge } of fr) {
    const picture = await fetch(badge.url);
    assert.deepEqual([picture.status, picture.headers.get("content-type")], [200, "image/png"]);
  }
  assert.equal((await fetch(`${base}/badges/nope.png`)).status, 404);
});

test("earned as one plays, told once, shown on the profile", async () => {
  assert.deepEqual((await ok(ana, "GET", `/users/${ana.id}`)).badges, ["first-player"]);
  await ok(ana, "PUT", "/profile/games/steam/620", { playTimeDeltaInSeconds: 9 * 3600, lastTimePlayed: new Date().toISOString() });
  assert.deepEqual(await notes(), ["first-player"]);
  await ok(ana, "PUT", "/profile/games/steam/620", { playTimeDeltaInSeconds: 3600, lastTimePlayed: new Date().toISOString() });
  const { id } = await ok(ana, "GET", "/profile/games/steam/620");
  await ok(ana, "PUT", "/profile/games/achievements", { id, achievements: [{ name: "FIRST", unlockTime: 1 }, { name: "RARE", unlockTime: 1 }] });
  await ok(ana, "POST", "/games/steam/620/reviews", { reviewHtml: "<p>Bien</p>", score: 5 });
  const profile = await ok(eve, "GET", `/users/${ana.id}`);
  assert.deepEqual(profile.badges, ["first-player", "reviews-1", "perfect-1", "playtime-10"]);
  assert.ok(Date.parse(profile.badgesDetails[0].unlockedAt) > 0);
  assert.equal((await notes()).length, 4);
  await ok(ana, "GET", `/users/${ana.id}`);
  assert.equal((await notes()).length, 4);
  await ok(ana, "PATCH", "/profile", { profileVisibility: "PRIVATE" });
  assert.deepEqual((await call(eve, "GET", `/users/${ana.id}`)).body.badges, []);
});
