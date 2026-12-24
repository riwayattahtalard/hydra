import { assetsOf, cards, screenshotsOf, cached, filterNames, findGame, remember, search, similarGames, STEAM_GENRES } from "../catalogue/games.ts";
import { firstGames } from "../catalogue/jobs.ts";
import { executablesOf } from "../catalogue/executables.ts";
import { addSource, describe } from "../catalogue/sources.ts";
import { serialKey } from "../catalogue/launchbox.ts";
import { titles } from "../catalogue/titles.ts";
import { fetchItems, getJson, steamLanguage } from "../catalogue/steam.ts";
import { identifyLate, requireUser } from "../auth.ts";
import { catalogue as db, db as main, type Row } from "../db.ts";
import { ApiError, HANDLED, list, rateLimit, route, skip, str, take, type Ctx } from "../http.ts";
import { achievementsOf, ensureGame } from "../library.ts";
import { raGameOf } from "../retroachievements.ts";
import { logError, parseJson } from "../util.ts";
import { reviewStats } from "./reviews.ts";

const HOUR = 60 * 60 * 1000;
const sourceIds = (ctx: Ctx) => list(ctx, "downloadSourceIds");
const rowsOf = (appIds: string[]) =>
  appIds.map((id) => findGame("steam", id)).filter((game) => game !== undefined).filter((game) => !game.adult);

// ---- home

const chart = (name: string) => rowsOf(cached<string[]>(`chart:${name}`) ?? []);
const popular = (condition: string, size: number, from: number) =>
  db.all(`SELECT * FROM games WHERE shop = 'steam' AND adult = 0 ${condition} ORDER BY popularity DESC, id LIMIT ? OFFSET ?`, size, from);

route("GET", "/catalogue/featured", async (ctx) => {
  await firstGames("steam");
  const games = chart("hot").filter((game) => parseJson<Row>(game.assets, {}).hero).slice(0, 8);
  const language = steamLanguage(ctx.query.get("language"));
  const ids = games.map((game) => game.object_id as string);
  const texts = language === "english" || ids.length === 0
    ? {}
    : await remember<Record<string, string>>(`featured:${language}:${ids.join(",")}`, 24 * HOUR, async () =>
        Object.fromEntries((await fetchItems(ids, language)).map((item) => [String(item.appid), item.basic_info?.short_description ?? ""])),
      ).catch(() => ({}) as Record<string, string>);
  return cards(games, []).map((card) => ({ ...card, description: texts[card.objectId] || card.description, uri: `/game/steam/${card.objectId}` }));
});
for (const name of ["hot", "weekly"]) {
  route("GET", `/catalogue/${name}`, async (ctx) => {
    await firstGames("steam");
    const games = chart(name);
    const page = games.length ? games.slice(skip(ctx), skip(ctx) + take(ctx, 12, 100)) : popular("", take(ctx, 12, 100), skip(ctx));
    return cards(page, sourceIds(ctx));
  });
}
route("GET", "/catalogue/achievements", async (ctx) => {
  await firstGames("steam");
  return cards(popular("AND achievements = 1", take(ctx, 12, 100), skip(ctx)), sourceIds(ctx));
});

// ---- search

/** More games than the catalogue has: what all the sources of an app list. */
const MAX_GAMES = 500_000;
const strings = (value: unknown, max = 200) => (Array.isArray(value) ? value.filter((v) => typeof v === "string" || typeof v === "number").slice(0, max).map(String) : []);
route("POST", "/catalogue/search", async (ctx) => {
  const body = await ctx.json();
  const size = Math.min(Math.max(1, Math.trunc(Number(body.take)) || 24), 200);
  // Recompiled games come from RecompLauncher's catalogue, not from here
  if (body.recompilation) return { edges: [], count: 0 };
  const shop = strings(body.shops).includes("launchbox") ? "launchbox" : "steam";
  await firstGames(shop);
  const { games, count } = search({
    title: typeof body.title === "string" ? body.title.slice(0, 200) : "",
    shop,
    sortBy: body.sortBy, sortOrder: body.sortOrder,
    tags: strings(body.tags).map(Number).filter(Number.isInteger), genres: strings(body.genres),
    developers: strings(body.developers), publishers: strings(body.publishers), platforms: strings(body.platforms),
    fingerprints: strings(body.downloadSourceFingerprints), games: Array.isArray(body.games) ? strings(body.games, MAX_GAMES) : undefined, deck: strings(body.deckCompatibility),
    year: body.releaseYear ?? undefined, take: size, skip: Math.max(0, Math.trunc(Number(body.skip)) || 0),
  });
  return { edges: cards(games, strings(body.downloadSourceIds)), count };
});
route("GET", "/catalogue/search/suggestions", (ctx) => {
  const title = (ctx.query.get("query") ?? "").slice(0, 200);
  if (!title.trim()) return [];
  const { games } = search({ title, shop: ctx.query.get("shop") === "launchbox" ? "launchbox" : "steam", take: take(ctx, 5, 20), skip: 0 });
  return cards(games, []).map(({ title, objectId, shop, iconUrl }) => ({ title, objectId, shop, iconUrl }));
});

const filters = async <T>(shop: "steam" | "launchbox", read: () => T) => {
  await firstGames(shop);
  return read();
};
route("GET", "/catalogue/filters", () => filters("launchbox", () => ({
  platforms: db.all("SELECT DISTINCT platform FROM games WHERE shop = 'launchbox' ORDER BY platform").map(({ platform }) => ({ key: platform, name: platform })),
  genres: filterNames("genre", "launchbox"), developers: filterNames("developer", "launchbox"), publishers: filterNames("publisher", "launchbox"),
})));
route("GET", "/catalogue/steam/developers", () => filters("steam", () => filterNames("developer", "steam")));
route("GET", "/catalogue/steam/publishers", () => filters("steam", () => filterNames("publisher", "steam")));
const tagNames = (locale: string | null) =>
  remember<{ tagid: number; name: string }[]>(`tags:${steamLanguage(locale)}`, 7 * 24 * HOUR, () => getJson(`https://store.steampowered.com/tagdata/populartags/${steamLanguage(locale)}`));
route("GET", "/catalogue/steam/tags", async (ctx) =>
  Object.fromEntries((await tagNames(ctx.query.get("language")).catch(() => [])).map((tag) => [tag.name, tag.tagid])));
route("GET", "/catalogue/steam/genres", async (ctx) => {
  // The app pairs the lists of two languages by their order
  const names = new Map((await tagNames(ctx.query.get("language")).catch(() => [])).map((tag) => [tag.tagid, tag.name]));
  const english = steamLanguage(ctx.query.get("language")) === "english";
  return STEAM_GENRES.map(([tag, name]) => (english ? name : (names.get(tag) ?? name)));
});
route("GET", "/catalogue/steam/executables", () => {
  const out: Record<string, { name: string; os: string }[]> = {};
  for (const row of db.all("SELECT * FROM executables")) (out[row.app_id] ??= []).push({ name: row.name, os: row.os });
  return out;
});
route("POST", "/catalogue/executables", async (ctx) => {
  const { games } = await ctx.json();
  if (!Array.isArray(games)) throw new ApiError(400, "request/bad-body");
  return games.slice(0, 1000).map((game) => ({
    shop: game?.shop, objectId: game?.objectId, executables: game?.shop === "steam" ? executablesOf(String(game.objectId)) : { windows: [], linux: [] },
  }));
});
route("GET", "/catalogue/:shop/:objectId/similar", async (ctx) => {
  const game = await ensureGame(ctx.params.shop!, ctx.params.objectId!);
  if (!game) return [];
  const ids = await remember(`similar:${game.id}`, 14 * 24 * HOUR, async () => similarGames(game));
  const rows = ids.slice(0, take(ctx, 9, 30)).map((id) => db.get("SELECT * FROM games WHERE id = ?", id)).filter((row) => row !== undefined);
  return cards(rows, sourceIds(ctx));
});

/** The app matches its download sources with these, on the user's computer. */
route("GET", "/catalogue/titles", async (ctx) => {
  await firstGames("steam");
  const { tag, bytes } = await titles(ctx.req.headers["if-none-match"]);
  const headers = { ETag: `"${tag}"`, "Cache-Control": "private, no-cache" };
  if (bytes) ctx.res.writeHead(200, { ...headers, "Content-Type": "application/zstd", "Content-Length": bytes.length }).end(bytes);
  else ctx.res.writeHead(304, headers).end();
  return HANDLED;
});

// ---- one game

const GAME = "/games/:shop/:objectId";
route("GET", GAME, async (ctx) => {
  const game = await ensureGame(ctx.params.shop!, ctx.params.objectId!);
  if (!game) throw new ApiError(404, "game/not-found");
  return {
    ...assetsOf(game), releaseDate: game.released ? new Date(game.released * 1000).toISOString() : null, platform: game.platform,
    retroAchievementsGameId: game.shop === "launchbox" ? await raGameOf(game.object_id).catch(() => null) : null,
  };
});
route("GET", `${GAME}/assets`, async (ctx) => {
  const game = await ensureGame(ctx.params.shop!, ctx.params.objectId!);
  if (!game) throw new ApiError(404, "game/not-found");
  return cards([game], sourceIds(ctx))[0];
});
route("GET", `${GAME}/stats`, (ctx) => {
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  const reviews = reviewStats(shop, objectId);
  return {
    downloadCount: db.get("SELECT count FROM downloads WHERE shop = ? AND object_id = ?", shop, objectId)?.count ?? 0,
    playerCount: main.get("SELECT COUNT(*) AS n FROM library WHERE shop = ? AND object_id = ? AND play_time + import_time > 0", shop, objectId)!.n,
    averageScore: reviews.score === null ? null : Math.round(reviews.score * 10) / 10, reviewCount: reviews.count,
  };
});
route("GET", `${GAME}/achievements`, (ctx) => achievementsOf(ctx.params.shop!, ctx.params.objectId!, ctx.query.get("language")));
route("GET", `${GAME}/how-long-to-beat`, () => []);
route("GET", `${GAME}/recompilations`, () => []);
route("GET", `${GAME}/protondb`, async (ctx) => {
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  if (shop !== "steam" || !/^\d{1,10}$/.test(objectId)) throw new ApiError(404, "game/not-found");
  const report = await remember<Row>(`protondb:${objectId}`, 7 * 24 * HOUR, () =>
    getJson(`https://www.protondb.com/api/v1/reports/summaries/${objectId}.json`, 10_000).catch((error) => {
      if (String(error).includes("404")) return {};
      throw error;
    }),
  ).catch(() => ({}) as Row);
  const deck = [null, "unsupported", "playable", "verified"][findGame(shop, objectId)?.deck ?? 0];
  return { tier: report.tier ?? null, deckCompatibility: deck, score: report.score ?? null };
});
route("GET", `${GAME}/download-sources`, async (ctx) => {
  const game = await ensureGame(ctx.params.shop!, ctx.params.objectId!);
  if (!game) return [];
  const rows = db.all(
    `SELECT r.*, s.name AS source_name FROM repacks r JOIN sources s ON s.id = r.source_id
     WHERE r.game_id = ? AND r.source_id IN (SELECT value FROM json_each(?)) ORDER BY r.upload_date DESC, r.id LIMIT ? OFFSET ?`,
    game.id, JSON.stringify(sourceIds(ctx)), take(ctx, 100, 1000), skip(ctx),
  );
  return rows.map((row) => ({
    id: row.id, title: row.title, fileSize: row.file_size, uris: parseJson(row.uris, []), ...(row.uri_groups ? { uriGroups: parseJson(row.uri_groups, []) } : {}),
    unavailableUris: [], uploadDate: row.upload_date, downloadSourceId: row.source_id, downloadSourceName: row.source_name, createdAt: row.created_at,
  }));
});
route("POST", `${GAME}/download`, (ctx) => {
  rateLimit(`download:${ctx.ip}`, 60, 60 * 60_000);
  db.run("INSERT INTO downloads VALUES (?, ?, 1) ON CONFLICT DO UPDATE SET count = count + 1", ctx.params.shop, ctx.params.objectId);
  return {};
});
route("GET", `${GAME}/artwork/:kind`, () => ({ data: [], page: 0, total: 0, limit: 50 }));

/** Console games by id, by disc serial or by ROM checksum. */
route("POST", "/games/shop-details", async (ctx) => {
  const body = await ctx.json();
  if (body.shop !== "launchbox") return [];
  const found = new Map<number, { game: Row; skus: Set<string>; crcs: Set<string> }>();
  const add = (game: Row | undefined) => {
    if (!game) return undefined;
    let entry = found.get(game.id);
    if (!entry) found.set(game.id, (entry = { game, skus: new Set(), crcs: new Set() }));
    return entry;
  };
  const byRom = (kind: string, value: string) =>
    db.get("SELECT g.* FROM roms r JOIN games g ON g.id = r.game_id WHERE r.kind = ? AND r.value = ? ORDER BY g.popularity DESC LIMIT 1", kind, value);
  for (const id of strings(body.objectIds, 1000)) add(findGame("launchbox", id));
  for (const sku of strings(body.skus, 1000)) {
    const key = serialKey(sku);
    // GameCube and Wii: the emulators give GW7E69, the lists give GW7E
    const game = byRom("serial", key) ?? (key.length === 6 ? byRom("serial", key.slice(0, 4)) : undefined);
    add(game)?.skus.add(sku);
  }
  for (const rom of Array.isArray(body.roms) ? body.roms.slice(0, 1000) : []) {
    const crc = String(rom?.crc32 ?? rom?.crc ?? rom ?? "").toUpperCase();
    if (/^[0-9A-F]{8}$/.test(crc)) add(byRom("crc", crc))?.crcs.add(crc);
  }
  return [...found.values()].map(({ game, skus, crcs }) => {
    const names = (value: string) => parseJson<string[]>(value, []);
    for (const row of db.all("SELECT shown FROM roms WHERE game_id = ? AND kind = 'serial'", game.id)) skus.add(row.shown);
    return {
      objectId: game.object_id, platform: game.platform, skus: [...skus], ...(body.roms ? { matchedCrc32s: [...crcs] } : {}),
      data: {
        title: game.title, description: game.description ?? "", developers: names(game.developers), publishers: names(game.publishers), genres: names(game.genres),
        screenshots: screenshotsOf(game),
        releaseDate: game.released ? new Date(game.released * 1000).toISOString() : null, platform: game.platform, assets: assetsOf(game),
      },
    };
  });
});

// ---- download sources

route("POST", "/download-sources", async (ctx) => {
  // The app sends this one signed out too, and its token may be stale
  const userId = ctx.userId ?? identifyLate(ctx.req);
  if (!userId) throw new ApiError(401, "auth/unauthorized");
  rateLimit(`source:${userId}`, 30, 60 * 60_000);
  return addSource(str((await ctx.json()).url, "download-source/bad-url", 2000));
});
route("POST", "/download-sources/sync", async (ctx) =>
  strings((await ctx.json()).ids, 500).map((id) => db.get("SELECT * FROM sources WHERE id = ?", id)).filter((row) => row !== undefined).map(describe));
route("POST", "/download-sources/changes", async (ctx) => {
  const { downloadSourceIds, games, since } = await ctx.json();
  const from = new Date(since ?? 0);
  if (!Array.isArray(games) || Number.isNaN(from.getTime())) throw new ApiError(400, "request/bad-body");
  const ids = JSON.stringify(strings(downloadSourceIds, 500));
  return games.slice(0, 5000).flatMap((game) => {
    const { n } = db.get(
      "SELECT COUNT(*) AS n FROM repacks WHERE game_id = (SELECT id FROM games WHERE shop = ? AND object_id = ?) AND created_at > ? AND source_id IN (SELECT value FROM json_each(?))",
      String(game?.shop), String(game?.objectId), from.toISOString(), ids,
    )!;
    return n ? [{ shop: game.shop, objectId: game.objectId, newDownloadOptionsCount: n }] : [];
  });
});

const MINE = "/profile/download-sources";
const mine = (userId: string) => main.all("SELECT url FROM user_sources WHERE user_id = ?", userId).map((row) => row.url as string);
route("GET", MINE, async (ctx) => {
  const urls = mine(requireUser(ctx));
  // The catalogue may have been rebuilt: read again what an account still lists
  for (const url of urls) if (!db.get("SELECT 1 FROM sources WHERE url = ?", url)) await addSource(url).catch((error) => logError("Source", error));
  return urls.map((url) => db.get("SELECT * FROM sources WHERE url = ?", url)).filter((row) => row !== undefined).map(describe);
});
route("POST", MINE, async (ctx) => {
  const userId = requireUser(ctx);
  const wanted = strings((await ctx.json()).urls, 200).filter((url) => URL.canParse(url)).map((url) => new URL(url).href);
  for (const url of wanted) {
    if (!db.get("SELECT 1 FROM sources WHERE url = ?", url)) {
      // A library that comes from another server brings its sources along
      rateLimit(`source:${userId}`, 30, 60 * 60_000);
      await addSource(url).catch(() => {});
    }
    if (db.get("SELECT 1 FROM sources WHERE url = ?", url)) main.run("INSERT OR IGNORE INTO user_sources VALUES (?, ?)", userId, url);
  }
  return {};
});
route("DELETE", MINE, (ctx) => {
  const userId = requireUser(ctx);
  if (ctx.query.get("all") === "true") main.run("DELETE FROM user_sources WHERE user_id = ?", userId);
  else {
    const source = db.get("SELECT url FROM sources WHERE id = ?", ctx.query.get("downloadSourceId"));
    if (source) main.run("DELETE FROM user_sources WHERE user_id = ? AND url = ?", userId, source.url);
  }
  return {};
});
