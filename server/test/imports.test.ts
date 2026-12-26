// Linked accounts. Steam, Epic and RetroAchievements are played by the test:
// nothing here leaves the computer.

import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { config } from "../src/config.ts";
import { otherImages, pickFiles, setLaunchboxUp } from "../src/catalogue/covers.ts";
import { account, base, call, catalogue, db, ok, type Account } from "./setup.ts";

const real = globalThis.fetch;
const asked: string[] = [];
let outside: (url: URL, init?: RequestInit) => unknown = () => undefined;
globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
  const url = new URL(input instanceof Request ? input.url : input);
  if (url.origin === base) return real(input, init);
  asked.push(url.href);
  const answer = outside(url, init);
  if (answer === undefined) throw new Error(`unexpected call to ${url.host}`);
  return answer instanceof Response ? answer : new Response(typeof answer === "string" ? answer : JSON.stringify(answer));
}) as typeof fetch;

const until = async (done: () => unknown) => {
  for (let i = 0; i < 100 && !done(); i++) await new Promise((next) => setTimeout(next, 20));
  assert.ok(done());
};
const DAY1 = "2024-01-01T10:00:00.000Z";
const DAY2 = "2025-02-02T10:00:00.000Z";

// ---- Steam

const STEAM = "/profile/integrations/steam";
async function linkSteam(who: Account, steamId: string, change: (query: URLSearchParams) => void = () => {}, valid = true) {
  const { authorizationUrl } = await ok(who, "GET", "/profile/oauth/steam/start?return_to=hydralauncher://steam-connected&lng=fr");
  const back = new URL(authorizationUrl).searchParams.get("openid.return_to")!;
  const query = new URL(back).searchParams;
  const given = {
    mode: "id_res", op_endpoint: "https://steamcommunity.com/openid/login", claimed_id: `https://steamcommunity.com/openid/id/${steamId}`, return_to: back,
    response_nonce: "n", signed: "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle", sig: "s",
  };
  for (const [name, value] of Object.entries(given)) query.set(`openid.${name}`, value);
  change(query);
  outside = (url, init) => {
    if (url.pathname === "/openid/login") {
      assert.equal((init!.body as URLSearchParams).get("openid.mode"), "check_authentication");
      return `ns:http://specs.openid.net/auth/2.0\nis_valid:${valid}\n`;
    }
    if (url.pathname.startsWith("/profiles/")) return "<profile><steamID><![CDATA[Gordon]]></steamID><avatarFull><![CDATA[https://avatars.example/a.jpg]]></avatarFull></profile>";
  };
  const answer = await fetch(`${base}/profile/oauth/steam/return?${query}`, { redirect: "manual" });
  assert.equal(answer.status, 302);
  return answer.headers.get("location")!;
}
async function syncSteam(who: Account, ...parts: object[][]) {
  const { syncRunId } = await ok(who, "POST", `${STEAM}/sync`);
  for (const [index, games] of parts.entries()) await ok(who, "PUT", `${STEAM}/sync/${syncRunId}/snapshot/chunks/${index}`, { totalChunks: parts.length, games });
  await ok(who, "POST", `${STEAM}/sync/${syncRunId}/snapshot/commit`);
}

test("Steam sign-in: only what Steam vouches for", async () => {
  const user = await account("sam");
  assert.deepEqual(await ok(user, "GET", STEAM), { connected: false });
  const ID = "76561190000000001";
  assert.match(await linkSteam(user, ID, () => {}, false), /error=steam-openid-invalid/);
  assert.match(await linkSteam(user, ID, (query) => query.set("state", "x.1.y")), /error=steam-openid-expired/);
  assert.match(await linkSteam(user, ID, (query) => query.set("openid.op_endpoint", "https://evil.example/")), /error=/);
  assert.match(await linkSteam(user, ID, (query) => query.set("openid.signed", "claimed_id")), /error=/);
  assert.match(await linkSteam(user, ID, (query) => query.set("openid.return_to", "https://evil.example/")), /error=/);
  assert.deepEqual(await ok(user, "GET", STEAM), { connected: false });
  assert.equal(await linkSteam(user, ID), "hydralauncher://steam-connected");
  const status = await ok(user, "GET", STEAM);
  assert.deepEqual([status.connected, status.steamId64, status.username, status.avatarUrl, status.lastSyncedAt], [true, ID, "Gordon", "https://avatars.example/a.jpg", null]);
  // One Steam account, one Marelle account
  assert.match(await linkSteam(await account("sam2"), ID), /already-linked/);
});

test("Steam sign-in refused by Steam: this PC's server takes the open session", async () => {
  const user = await account("sam3");
  const ID = "76561190000000033";
  const send = (steamId64: unknown) => call(user, "POST", "/profile/oauth/steam/session", { steamId64 });
  outside = (url) => (url.pathname.startsWith("/profiles/") ? "<profile><steamID><![CDATA[Alyx]]></steamID></profile>" : undefined);
  // Others use this server: Steam's word is needed
  assert.equal((await send(ID)).status, 403);
  assert.deepEqual(await ok(user, "GET", STEAM), { connected: false });
  config.local = true;
  try {
    for (const wrong of ["", "123", "7656119000000000x", 5, undefined]) assert.equal((await send(wrong)).status, 400);
    assert.equal((await send(ID)).status, 200);
    const status = await ok(user, "GET", STEAM);
    assert.deepEqual([status.connected, status.steamId64, status.username], [true, ID, "Alyx"]);
    assert.equal((await send("76561190000000001")).status, 409); // linked to sam
    assert.equal((await ok(user, "GET", STEAM)).steamId64, ID);
  } finally {
    config.local = false;
  }
});

test("a Steam library joins, follows and leaves", async () => {
  const user = await account("stella");
  assert.equal((await call(user, "POST", `${STEAM}/sync`)).status, 409, "not linked");
  await linkSteam(user, "76561190000000002");
  await ok(user, "PUT", "/profile/games/steam/400", { playTimeDeltaInSeconds: 100, lastTimePlayed: DAY1 });
  await syncSteam(user,
    [{ steamAppId: 400, name: "Portal", playTimeInSeconds: 1000, lastPlayedAt: DAY2, achievements: [{ name: "FIRST", unlockTime: DAY1 }] }],
    [{ steamAppId: 400, name: "Portal", playTimeInSeconds: 1000, lastPlayedAt: DAY2, achievements: [{ name: "RARE", unlockTime: DAY2 }] },
      { steamAppId: 620, name: "Portal 2", playTimeInSeconds: 50, lastPlayedAt: null }, { steamAppId: "x", name: "?" }]);
  const both = await ok(user, "GET", "/profile/games/steam/400");
  assert.deepEqual([both.playTimeInSeconds, both.runtimeByPlatform, both.lastTimePlayed, both.source, both.hasActiveSteamImport], [1100, { hydra: 100, steam: 1000, epic: 0 }, DAY2, "hydra", true]);
  assert.deepEqual([both.unlockedAchievementCount, both.achievementsPointsEarnedSum], [2, 90]);
  assert.equal((await ok(user, "GET", "/profile/games/steam/620")).source, "steam");
  const status = await ok(user, "GET", STEAM);
  assert.equal(status.latestSyncRun.status, "SUCCEEDED");
  assert.ok(status.lastSyncedAt);
  assert.equal((await ok(user, "GET", `/users/${user.id}/stats`)).totalPlayTimeInSeconds.value, 1150);

  // One game after a session, without its achievements: they stay
  await ok(user, "PUT", `${STEAM}/games/400`, { playTimeInSeconds: 1200, lastPlayedAt: null });
  const after = await ok(user, "GET", "/profile/games/steam/400");
  assert.deepEqual([after.playTimeInSeconds, after.lastTimePlayed, after.unlockedAchievementCount], [1300, DAY2, 2]);
  // Gone from the Steam account
  await syncSteam(user, [{ steamAppId: 400, name: "Portal", playTimeInSeconds: 1200, lastPlayedAt: DAY2 }]);
  assert.equal((await call(user, "GET", "/profile/games/steam/620")).status, 404);

  // Unlinked, the games kept, then dropped
  await ok(user, "PUT", "/profile/games/achievements", { id: after.id, achievements: [{ name: "first", unlockTime: Date.parse(DAY1) }] });
  await ok(user, "DELETE", "/profile/oauth/steam?deleteImportedData=false");
  const kept = await ok(user, "GET", STEAM);
  assert.deepEqual([kept.connected, kept.snapshotPreserved], [false, true]);
  const still = await ok(user, "GET", "/profile/games/steam/400");
  assert.deepEqual([still.playTimeInSeconds, still.hasActiveSteamImport], [1300, false]);
  await ok(user, "DELETE", "/profile/oauth/steam?deleteImportedData=true");
  assert.deepEqual(await ok(user, "GET", STEAM), { connected: false });
  const own = await ok(user, "GET", "/profile/games/steam/400");
  assert.deepEqual([own.playTimeInSeconds, own.unlockedAchievementCount, own.lastTimePlayed], [100, 1, DAY1], "what Marelle saw itself stays");
});

test("a session Steam counts is in the day, not twice in the total", async () => {
  const user = await account("steamday");
  await linkSteam(user, "76561190000000009");
  await syncSteam(user, [{ steamAppId: 400, name: "Portal", playTimeInSeconds: 1000, lastPlayedAt: DAY1 }]);
  const now = new Date().toISOString();
  const played = (body: object) => ok(user, "PUT", "/profile/games/steam/400", { playTimeDeltaInSeconds: 0, lastTimePlayed: now, ...body });
  await played({});
  await played({ accountPlayTimeDeltaInSeconds: 600 });
  await played({ accountPlayTimeDeltaInSeconds: 393 });
  await ok(user, "PUT", `${STEAM}/games/400`, { playTimeInSeconds: 1900, lastPlayedAt: now });
  const total = async () => (await ok(user, "GET", "/profile/games/steam/400")).playTimeInSeconds;
  assert.equal(await total(), 1900, "Steam's own total");
  const activity = async () => (await ok(user, "GET", "/users/me/play-activity")).days.map((day: any) => day.seconds);
  assert.deepEqual(await activity(), [993]);
  const bilan = await ok(user, "GET", `/profile/bilan?year=${now.slice(0, 4)}`);
  assert.deepEqual([bilan.seconds, bilan.days, bilan.sessions, bilan.streak], [993, 1, 1, 1]);

  // Counted here too on the same day, then set by hand and taken back
  await played({ playTimeDeltaInSeconds: 100 });
  assert.deepEqual([await total(), await activity()], [2000, [1093]]);
  await ok(user, "PUT", "/profile/games/steam/400/playtime", { playTimeInSeconds: 5000 });
  await ok(user, "DELETE", "/profile/games/steam/400/playtime");
  assert.equal(await total(), 2000, "Steam's part isn't added again");
});

test("a sync that stops halfway changes nothing", async () => {
  const user = await account("sid");
  await linkSteam(user, "76561190000000003");
  await syncSteam(user, [{ steamAppId: 10, name: "Counter-Strike", playTimeInSeconds: 5 }]);
  const first = (await ok(user, "POST", `${STEAM}/sync`)).syncRunId;
  await ok(user, "PUT", `${STEAM}/sync/${first}/snapshot/chunks/0`, { totalChunks: 2, games: [] });
  assert.equal((await call(user, "POST", `${STEAM}/sync/${first}/snapshot/commit`)).status, 409);
  assert.equal((await call(user, "PUT", `${STEAM}/sync/${first}/snapshot/chunks/2`, { totalChunks: 2, games: [] })).status, 400);
  const second = (await ok(user, "POST", `${STEAM}/sync`)).syncRunId;
  assert.equal((await call(user, "PUT", `${STEAM}/sync/${first}/snapshot/chunks/1`, { totalChunks: 2, games: [] })).status, 409, "another took its place");
  const other = await account("sid2");
  await linkSteam(other, "76561190000000004");
  assert.equal((await call(other, "POST", `${STEAM}/sync/${second}/snapshot/commit`)).status, 409, "somebody else's");
  await ok(user, "DELETE", `${STEAM}/sync/${second}`);
  assert.equal((await ok(user, "GET", "/profile/games/steam/10")).playTimeInSeconds, 5);
  // Another Steam account: the first one's games leave
  await linkSteam(user, "76561190000000005");
  assert.equal((await call(user, "GET", "/profile/games/steam/10")).status, 404);
});

// ---- Epic

const EPIC = "/profile/integrations/epic";
test("an Epic library", async () => {
  const [user, other] = [await account("erik"), await account("erik2")];
  const id = "0123456789abcdef0123456789abcdef";
  const tokens: Record<string, string> = { "tok-1": id, "tok-2": "f".repeat(32) };
  outside = (url, init) => {
    assert.equal(url.host, "account-public-service-prod03.ol.epicgames.com");
    const known = tokens[new Headers(init!.headers).get("authorization")!.replace("bearer ", "")];
    return known ? { account_id: known } : new Response("{}", { status: 401 });
  };
  const connect = (who: Account, epicAccountId: string, accessToken: string) => call(who, "POST", EPIC, { epicAccountId, displayName: "Erik", accessToken });
  assert.equal((await connect(user, id, "bad")).status, 422);
  assert.equal((await connect(user, id, "tok-2")).status, 422, "somebody else's token");
  const { status, body } = await connect(user, id, "tok-1");
  assert.equal(status, 200);
  assert.match(body.connectionId, /^[0-9a-zA-Z]{8,128}$/);
  assert.equal((await connect(user, "f".repeat(32), "tok-2")).body.message, "profile/epic-disconnect-required");
  assert.equal((await connect(other, id, "tok-1")).status, 409);
  assert.equal((await connect(user, id, "tok-1")).body.connectionId, body.connectionId, "signed in again");
  assert.doesNotMatch(JSON.stringify(db.all("SELECT * FROM links")), /tok-1/);

  const connectionId = body.connectionId;
  assert.equal((await call(user, "POST", `${EPIC}/sync`, { connectionId: "other", trigger: "MANUAL" })).body.message, "profile/epic-connection-changed");
  const { syncRunId } = await ok(user, "POST", `${EPIC}/sync`, { connectionId, trigger: "FIRST_LINK" });
  assert.equal((await ok(user, "GET", `${EPIC}/sync/${syncRunId}`)).status, "PENDING");
  await ok(user, "PUT", `${EPIC}/sync/${syncRunId}/snapshot/chunks/0`, {
    connectionId, totalChunks: 1, games: [
      { namespace: "ns", catalogItemId: "item", artifactIds: ["Art"], name: "Portal™ 2", playTimeInSeconds: 700, dlcs: [{ title: "Extra" }] },
      { namespace: "ns", catalogItemId: "none", artifactIds: ["B"], name: "Only at Epic", playTimeInSeconds: 0 }],
  });
  await ok(user, "POST", `${EPIC}/sync/${syncRunId}/snapshot/commit`, { connectionId });
  const run = (await ok(user, "GET", EPIC)).latestSyncRun;
  assert.deepEqual([run.trigger, run.status, run.gamesCount, run.error], ["FIRST_LINK", "SUCCEEDED", 2, null]);

  const path = `/profile/games/epic/${encodeURIComponent("ns:item")}`;
  const game = await ok(user, "GET", path);
  assert.deepEqual([game.objectId, game.shop, game.title, game.playTimeInSeconds, game.source, game.hasActiveEpicImport], ["ns:item", "epic", "Portal™ 2", 700, "epic", true]);
  assert.deepEqual(game.epicImport, { connectionId, artifactIds: ["Art"], dlcs: [{ title: "Extra" }] });
  assert.match(game.coverImageUrl, /apps\/620\//, "Steam's pictures of the same game");
  await ok(user, "PUT", `${EPIC}/games/${encodeURIComponent("ns:item")}`, { connectionId, artifactIds: ["Art"], playTimeInSeconds: 900 });
  assert.deepEqual([(await ok(user, "GET", path)).playTimeInSeconds, (await ok(user, "GET", path)).epicImport.artifactIds], [900, ["Art"]]);
  assert.equal((await ok(user, "POST", `${EPIC}/achievement-targets`, { connectionId, objectIds: ["ns:item"] })).targets[0].status, "unsupported");
  await ok(user, "DELETE", `${EPIC}?connectionId=${connectionId}`);
  assert.equal((await call(user, "GET", path)).status, 404);
  assert.equal((await connect(other, id, "tok-1")).status, 200, "free again");
});

// ---- RetroAchievements

const RETRO = "/profile/integrations/retroachievements";
test("RetroAchievements: progress and the list of a console game", async () => {
  const user = await account("rita");
  await ok(user, "POST", "/profile/games", { objectId: "7", shop: "launchbox", playTimeInMilliseconds: 0 });
  assert.equal((await ok(user, "GET", "/games/launchbox/7")).retroAchievementsGameId, null, "no key yet");
  assert.deepEqual(await ok(user, "GET", "/games/launchbox/7/achievements"), []);
  let revoked = false;
  outside = (url, init) => {
    if (url.pathname === "/dorequest.php") return (init!.body as URLSearchParams).get("p") === "good pass" ? { Success: true, Token: "t" } : { Success: false, Error: "Invalid user/password combination.", Code: "invalid_credentials" };
    if (url.searchParams.get("y") !== "good-key" || revoked) return new Response("{}", { status: 401 });
    const game = { "1": { ID: 11, Title: "Hop", Description: "d", Points: 5, BadgeName: "00011", NumAwarded: 25, DisplayOrder: 2 }, "2": { ID: 12, Title: "Skip", Points: 10, BadgeName: "00012", NumAwarded: 1, DisplayOrder: 1 } };
    switch (/API_(\w+)\.php/.exec(url.pathname)?.[1]) {
      case "GetUserProfile": return { User: "Rita" };
      case "GetGameList":
        assert.equal(url.searchParams.get("i"), "21");
        return [{ ID: 900, Title: "~Hack~ Kingdom Hearts" }, { ID: 901, Title: "Kingdom Hearts | KH" }, { ID: 902, Title: "Other" }];
      case "GetGameExtended": return { ID: 901, NumDistinctPlayers: 100, Achievements: game };
      case "GetGameInfoAndUserProgress":
        assert.deepEqual([url.searchParams.get("g"), url.searchParams.get("u")], ["901", "Rita"]);
        return { ID: 901, Achievements: { "1": { ...game["1"], DateEarned: "2024-01-01 10:00:00", DateEarnedHardcore: "2024-01-01 10:00:00" }, "2": { ...game["2"], DateEarned: null } } };
    }
  };
  const connect = (password: string, webApiKey: string) => call(user, "POST", `${RETRO}/connect`, { username: "rita", password, webApiKey });
  assert.equal((await connect("", "good-key")).body.message, "profile/retroachievements-missing-credentials");
  assert.equal((await connect("wrong", "good-key")).body.message, "profile/retroachievements-invalid-password");
  assert.equal((await connect("good pass", "bad")).body.message, "profile/retroachievements-invalid-web-api-key");
  assert.deepEqual((await connect("good pass", "good-key")).body, { connected: true, username: "Rita", retroAchievementsAccountStatus: "active" });
  assert.doesNotMatch(JSON.stringify(db.all("SELECT * FROM links")), /good/, "the key is sealed, the password isn't kept");
  // The library is read at once
  await until(() => db.get("SELECT 1 FROM unlocks WHERE user_id = ?", user.id));
  assert.equal((await ok(user, "GET", "/games/launchbox/7")).retroAchievementsGameId, 901);
  const list = await ok(user, "GET", "/games/launchbox/7/achievements");
  assert.deepEqual(list.map((entry: any) => [entry.name, entry.points, entry.globalUnlockPercentage]), [["12", 10, 1], ["11", 5, 25]]);
  assert.equal(list[1].icongray, "https://media.retroachievements.org/Badge/00011_lock.png");
  const row = await ok(user, "GET", "/profile/games/launchbox/7");
  assert.deepEqual([row.achievementCount, row.unlockedAchievementCount, row.achievementsPointsEarnedSum], [2, 1, 5]);

  revoked = true;
  await ok(user, "POST", "/profile/games/launchbox/7/retroachievements/sync");
  await until(() => db.get("SELECT 1 FROM links WHERE status = 'invalid_credentials'"));
  assert.equal((await ok(user, "GET", RETRO)).retroAchievementsAccountStatus, "invalid_credentials");
  assert.equal((await ok(user, "GET", "/games/launchbox/7/achievements")).length, 2, "known lists stay");
  await ok(user, "DELETE", `${RETRO}?deleteAchievements=true`);
  assert.equal((await ok(user, "GET", "/profile/games/launchbox/7")).unlockedAchievementCount, 0);
  assert.deepEqual(await ok(user, "GET", RETRO), { connected: false });
});

// ---- covers

test("covers come from libretro while LaunchBox is down", async () => {
  const files = pickFiles(["Kingdom Hearts (Japan).png", "Kingdom Hearts (USA) (Beta).png", "Kingdom Hearts (USA).png", "007 - Agent Under Fire (Europe).png", "notes.txt"]);
  assert.equal(files.get("kingdom hearts"), "Kingdom Hearts (USA).png");
  assert.equal(files.get("007 agent under fire"), "007 - Agent Under Fire (Europe).png");
  catalogue.run("INSERT INTO covers VALUES ('7', 'Sony_-_PlayStation_2', 'Kingdom Hearts (USA).png', 'Kingdom Hearts (USA).png', NULL)");
  const other = otherImages("7");
  assert.equal(other.cover, "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/Named_Boxarts/Kingdom%20Hearts%20(USA).png");
  const look = async () => {
    const [details] = await ok(null, "POST", "/games/shop-details", { shop: "launchbox", objectIds: ["7"] });
    return [details.data.assets.coverImageUrl, details.data.screenshots[0]];
  };
  assert.deepEqual(await look(), ["https://images.launchbox-app.com/c.png", "https://images.launchbox-app.com/a.png"]);
  setLaunchboxUp(false);
  assert.deepEqual(await look(), [other.cover, other.shot]);
  setLaunchboxUp(true);
});
