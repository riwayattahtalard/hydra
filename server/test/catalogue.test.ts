import "./env.ts";
import { readManifest } from "../src/catalogue/saverules.ts";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";
import { gzipSync, zstdDecompressSync } from "node:zlib";
import { fetchPublic, isPublicAddress } from "../src/catalogue/fetch-public.ts";
import { forgetUnseen, saveGames } from "../src/catalogue/games.ts";
import { elements, readDat, readMetadata, saveAlternates, serialKey } from "../src/catalogue/launchbox.ts";
import { matchTitle, readSource, saveSource } from "../src/catalogue/sources.ts";
import { writeTitles } from "../src/catalogue/titles.ts";
import { normalizeTitle } from "../src/util.ts";
import { account, base, call, catalogue, ok } from "./setup.ts";

const search = async (body: object) => {
  const { edges, count } = await ok(null, "POST", "/catalogue/search", { take: 24, skip: 0, sortBy: "popularity", sortOrder: "desc", ...body });
  return { titles: edges.map((edge: any) => edge.title), count };
};

test("search: words, order, filters, no adults-only game", async () => {
  assert.deepEqual(await search({ title: "portal" }), { titles: ["Portal", "Portal 2"], count: 2 });
  assert.deepEqual((await search({ title: "port 2" })).titles, ["Portal 2"]);
  assert.deepEqual((await search({ title: `"*' OR (` })).titles, []);
  assert.deepEqual((await search({})).titles, ["Portal 2", "Counter-Strike", "Portal"]);
  assert.deepEqual((await search({ sortBy: "alphabetical", sortOrder: "asc" })).titles, ["Counter-Strike", "Portal", "Portal 2"]);
  assert.deepEqual((await search({ sortBy: "hydraScore", take: 1 })).titles, ["Portal"]);
  assert.deepEqual((await search({ sortBy: "releaseDate", sortOrder: "asc", take: 1 })).titles, ["Counter-Strike"]);
  assert.deepEqual((await search({ tags: [19, 21] })).titles, ["Portal 2"]);
  assert.deepEqual((await search({ deckCompatibility: ["verified"] })).titles, ["Portal"]);
  assert.deepEqual((await search({ developers: ["Valve"], releaseYear: { gte: 2010 } })).titles, ["Portal 2"]);
  assert.deepEqual((await search({ shops: ["launchbox"], platforms: ["Sony Playstation 2"] })).titles, ["Kingdom Hearts"]);
  assert.equal((await ok(null, "GET", "/catalogue/search/suggestions?query=por&limit=1")).length, 1);
  assert.equal((await ok(null, "GET", "/catalogue/steam/620/similar?take=9"))[0].title, "Portal");
});

test("search: only the games the app's sources list, its body gzipped", async () => {
  assert.deepEqual((await search({ games: ["steam:620", "steam:99", "launchbox:7", "steam:404"] })).titles, ["Portal 2"]);
  assert.deepEqual((await search({ shops: ["launchbox"], games: ["steam:620", "launchbox:7"] })).titles, ["Kingdom Hearts"]);
  assert.equal((await search({ games: [] })).count, 0);
  const many = [...Array(60_000).keys()].map((id) => `steam:${id + 1_000_000}`);
  const response = await fetch(`${base}/catalogue/search`, {
    method: "POST", headers: { "Content-Type": "application/json", "Content-Encoding": "gzip" },
    body: gzipSync(JSON.stringify({ take: 24, skip: 0, games: [...many, "steam:400"] })),
  });
  assert.equal(((await response.json()) as any).count, 1);
});

test("the titles for the app's sources: the format it reads, sent once", async () => {
  saveAlternates([["7", "Kingdom Hearts: Final Mix"], ["7", ""], ["404", "Nobody"]]);
  const get = (tag?: string) => fetch(`${base}/catalogue/titles`, { headers: tag ? { "If-None-Match": tag } : {} });
  const first = await get();
  assert.equal(first.headers.get("content-type"), "application/zstd");
  const data = JSON.parse(zstdDecompressSync(Buffer.from(await first.arrayBuffer())).toString("utf8"));
  assert.deepEqual(data.steam.find((row: any) => row[0] === "620"), ["620", "Portal 2", null, 0]);
  assert.deepEqual(data.epic, []);
  assert.deepEqual(data.launchbox.ps2, [["7", "Kingdom Hearts", ["Kingdom Hearts: Final Mix"], ["SLUS-20370"]]]);
  assert.deepEqual(data.launchbox.gamecube, [["8", "007: Agent Under Fire", [], ["DL-DOL-GW7E-USA"]]]);
  assert.deepEqual(data.launchbox.nes, []);
  const tag = first.headers.get("etag")!;
  assert.equal((await get(tag)).status, 304);
  // The same catalogue keeps its tag, a new game changes it
  assert.equal(`"${await writeTitles()}"`, tag);
  saveGames([{ shop: "steam", objectId: "777", title: "Lucky" }], 1);
  await writeTitles();
  const second = await get(tag);
  assert.equal(second.status, 200);
  assert.notEqual(second.headers.get("etag"), tag);
  catalogue.run("DELETE FROM games_fts WHERE rowid = (SELECT id FROM games WHERE object_id = '777')");
  catalogue.run("DELETE FROM games WHERE object_id = '777'");
});

test("a renamed game is found by its new name, a removed one no more", async () => {
  saveGames([{ shop: "steam", objectId: "555", title: "Old Zebra" }], 2);
  saveGames([{ shop: "steam", objectId: "555", title: "New Yak" }], 3);
  assert.equal((await search({ title: "zebra" })).count, 0);
  assert.equal((await search({ title: "yak" })).count, 1);
  catalogue.run("UPDATE games SET seen = 4 WHERE shop = 'steam' AND object_id <> '555'");
  forgetUnseen("steam", 4);
  assert.equal((await search({ title: "yak" })).count, 0);
});

test("console games by disc serial and ROM checksum", async () => {
  const details = (body: object) => ok(null, "POST", "/games/shop-details", { shop: "launchbox", language: "en", ...body });
  const [kingdom] = await details({ skus: ["SLUS-20370"] });
  assert.deepEqual([kingdom.objectId, kingdom.data.title, kingdom.data.screenshots], ["7", "Kingdom Hearts", ["https://images.launchbox-app.com/a.png"]]);
  assert.deepEqual((await details({ skus: ["GW7E69"] }))[0].skus.sort(), ["DL-DOL-GW7E-USA", "GW7E69"]);
  assert.deepEqual((await details({ platform: "nes", hashFormat: "headerless-v1", roms: [{ crc32: "d445f698" }, { crc32: "00000000" }] }))[0].matchedCrc32s, ["D445F698"]);
  assert.equal((await details({ objectIds: ["7", "404"] })).length, 1);
});

test("reading LaunchBox's file in small pieces, and libretro's lists", async () => {
  const xml = `<LaunchBox><Game><Name>Ico &amp; Yorda</Name><Platform>Sony Playstation 2</Platform><DatabaseID>1</DatabaseID><Genres>Adventure; Puzzle</Genres><CommunityRating>4.5</CommunityRating></Game><Game><Name>Other</Name><Platform>Atari 2600</Platform><DatabaseID>2</DatabaseID></Game><GameAlternateName><AlternateName>ICO</AlternateName><DatabaseID>1</DatabaseID></GameAlternateName><GameImage><DatabaseID>1</DatabaseID><FileName>eu.png</FileName><Type>Box - Front</Type><Region>Europe</Region></GameImage><GameImage><DatabaseID>1</DatabaseID><FileName>us.png</FileName><Type>Box - Front</Type><Region>North America</Region></GameImage></LaunchBox>`;
  async function* pieces() {
    for (let i = 0; i < xml.length; i += 7) yield xml.slice(i, i + 7);
  }
  let blocks = 0;
  for await (const _ of elements(pieces(), ["Game", "GameImage", "GameAlternateName"])) blocks++;
  assert.equal(blocks, 5);
  const { games, alternates } = await readMetadata(pieces());
  assert.equal(games.size, 1);
  const game = games.get("1")!;
  assert.deepEqual([game.title, game.genres, game.rating, game.assets, alternates], ["Ico & Yorda", ["Adventure", "Puzzle"], 90, { cover: "us.png" }, [["1", "ICO"]]]);

  const dat = `clrmamepro (\n\tname "x"\n)\ngame (\n\tname "Ico (USA) (Rev 1)"\n\tserial "SCUS-97113"\n\trom ( name "a" size 1 crc 0a0B0c0D serial "SCUS-97113, SCUS-97159" )\n)\n`;
  assert.deepEqual([...readDat(dat)], [{ title: "Ico", serials: ["SCUS-97113", "SCUS-97159"], crcs: ["0A0B0C0D"] }]);
  assert.deepEqual([serialKey("slus_203.70"), serialKey("DL-DOL-GW7E-USA"), serialKey("RVL-SP3E-USA-B0")], ["SLUS20370", "GW7E", "SP3E"]);
});

test("a listed title finds its game, not a neighbour", () => {
  const games = ["Portal", "Portal 2", "The Witcher 3: Wild Hunt", "Doom", "It"].map(normalizeTitle);
  const find = (title: string) => games[matchTitle(title, (norm) => (games.includes(norm) ? games.indexOf(norm) : undefined)) ?? 99];
  assert.equal(find("Portal 2 (v1.4 + 3 DLCs) [Repack]"), "portal 2");
  assert.equal(find("The Witcher 3 - Wild Hunt Complete Edition v4.04"), "witcher 3 wild hunt");
  assert.equal(find("Portal 3"), undefined);
  assert.equal(find("Doom Eternal"), "doom", "known limit: only when the longer name isn't in the catalogue");
  assert.equal(find("It Takes Two Deluxe"), undefined);
});

test("sources: only the public internet, a clear answer when unreadable", async () => {
  for (const address of ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.20.0.1", "169.254.169.254", "100.100.1.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "2002:c0a8:0101::1"]) {
    assert.equal(isPublicAddress(address), false, address);
  }
  for (const address of ["1.1.1.1", "2606:4700::1111"]) assert.equal(isPublicAddress(address), true, address);
  const inside = createServer((_req, res) => res.end("{}")).listen(0, "127.0.0.1");
  await new Promise((done) => inside.once("listening", done));
  const { port } = inside.address() as AddressInfo;
  for (const host of ["127.0.0.1", "localhost", "[::1]", "2130706433", "0x7f.1"]) await assert.rejects(fetchPublic(`http://${host}:${port}/`, 1000), /public|EACCES/, host);
  await assert.rejects(fetchPublic("file:///etc/passwd", 1000), /only http/);
  inside.close();

  const user = await account("kim");
  assert.equal((await call(null, "POST", "/download-sources", { url: "https://example.org/a.json" })).status, 401);
  assert.equal((await call(user, "POST", "/download-sources", { url: `http://127.0.0.1:${port}/` })).body.message, "download-source/unreadable");
  assert.equal((await call(user, "POST", "/download-sources", { url: "nope" })).status, 400);
});

test("a source's entries reach the game page and count as new", async () => {
  const user = await account("lee");
  const url = "https://example.org/list.json";
  catalogue.run("INSERT INTO sources (id, url, name, fingerprint, status, created_at) VALUES ('src00001', ?, 'x', 'finger', 'MATCHING', 'now')", url);
  const entries = (titles: string[]) => readSource(Buffer.from(JSON.stringify({ name: "My list", downloads: titles.map((title) => ({ title, uris: ["magnet:?xt=1"], uploadDate: "2026-01-01", fileSize: "1 GB" })) })));
  saveSource("src00001", entries(["Portal 2 v2.0", "Unknown Thing Here"]), "h1");
  const before = new Date().toISOString();
  const mine = "/profile/download-sources";
  await ok(user, "POST", mine, { urls: [url, "http://192.168.1.1/unknown.json"] });
  const [source] = await ok(user, "GET", mine);
  assert.deepEqual([source.id, source.name, source.status, source.downloadCount], ["src00001", "My list", "MATCHED", 2]);
  const options = await ok(null, "GET", "/games/steam/620/download-sources?take=100&skip=0&downloadSourceIds[]=src00001");
  assert.deepEqual([options.length, options[0].title, options[0].downloadSourceName], [1, "Portal 2 v2.0", "My list"]);
  assert.deepEqual(await ok(null, "GET", "/games/steam/620/download-sources?take=100&skip=0"), [], "only the sources asked for");
  const edges = (await ok(null, "POST", "/catalogue/search", { downloadSourceFingerprints: ["finger"], downloadSourceIds: ["src00001"], take: 10, skip: 0 })).edges;
  assert.deepEqual([edges.length, edges[0].downloadSources], [1, ["My list"]]);

  await new Promise((done) => setTimeout(done, 5));
  saveSource("src00001", entries(["Portal 2 v2.0", "Portal 2 v3.0"]), "h2");
  const changes = await ok(null, "POST", "/download-sources/changes", { downloadSourceIds: ["src00001"], games: [{ shop: "steam", objectId: "620" }, { shop: "steam", objectId: "400" }], since: before });
  assert.deepEqual(changes, [{ shop: "steam", objectId: "620", newDownloadOptionsCount: 1 }]);
  await ok(user, "DELETE", `${mine}?all=false&downloadSourceId=src00001`);
  assert.deepEqual(await ok(user, "GET", mine), []);
});

test("save rules: by Steam id, with the folders every game may have", async () => {
  const games = readManifest(`"A: Game":
  files:
    "<base>/save \\"1\\"/*.sav":
      tags:
        - save
        - config
      when:
        - os: windows
          store: steam
        - bit: 64
    $XDG_DATA_HOME/game: {}
  installDir:
    A Game: {}
  launch:
    "<base>/Bin/Game.EXE":
      - when:
          - os: windows
  steam:
    id: 12
Other:
  files:
    "<home>/other": {}
  steam:
    id: 12
No Steam:
  files:
    "<home>/none": {}
`);
  assert.deepEqual([...games.keys()], ["12"]);
  assert.deepEqual([games.get("12")!.installDirs, games.get("12")!.executables], [["A Game"], ["bin/game.exe"]]);
  const user = await account("rupert");
  assert.equal((await call(user, "GET", "/games/steam/12/save-rules")).status, 503, "not downloaded yet: the app asks again soon");
  catalogue.run("INSERT INTO save_rules VALUES ('12', ?)", JSON.stringify(games.get("12")));
  const rules = await ok(user, "GET", "/games/steam/12/save-rules");
  assert.deepEqual(Object.keys(rules).sort(), ["executables", "files", "formatVersion", "installDirs", "objectId", "revision", "shop"]);
  assert.deepEqual(rules.files.slice(0, 4), [
    { path: '<base>/save "1"/*.sav', tags: ["save", "config"], when: [{ os: "windows", store: "steam" }] },
    { path: "$XDG_DATA_HOME/game", tags: [], when: [] },
    { path: "<home>/other", tags: [], when: [] },
    { path: "<winAppData>/Goldberg SteamEmu Saves/12", tags: [], when: [] },
  ]);
  assert.equal((await ok(user, "GET", "/games/steam/13/save-rules")).files.length, 8);
  assert.equal((await call(user, "GET", "/games/launchbox/13/save-rules")).status, 404);
});
