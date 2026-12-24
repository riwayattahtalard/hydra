// Catalogue rows: how they are written, read and searched.

import { config } from "../config.ts";
import { catalogue as db, type Row } from "../db.ts";
import { normalizeTitle, parseJson } from "../util.ts";
import { launchboxUp, otherImages } from "./covers.ts";

export interface GameInput {
  shop: "steam" | "launchbox";
  objectId: string;
  title: string;
  platform?: string | null;
  released?: number | null;
  popularity?: number;
  rating?: number | null;
  achievements?: boolean;
  deck?: number;
  adult?: boolean;
  description?: string | null;
  developers?: string[];
  publishers?: string[];
  genres?: string[];
  tags?: number[];
  assets?: Record<string, string | undefined>;
  screenshots?: string[];
}

/** Steam's own genres, as store tags. The order is the genre list's. */
export const STEAM_GENRES: [tag: number, name: string][] = [
  [19, "Action"], [21, "Adventure"], [597, "Casual"], [493, "Early Access"], [113, "Free to Play"], [492, "Indie"],
  [128, "Massively Multiplayer"], [699, "Racing"], [122, "RPG"], [599, "Simulation"], [701, "Sports"], [9, "Strategy"],
];

/** Games written at a time: the API waits for the end of a transaction before it writes. */
const BATCH = 100;

/** Adds or updates games. `run` marks them as seen by a sync. */
export function saveGames(games: GameInput[], run: number) {
  for (let i = 0; i < games.length; i += BATCH) saveBatch(games.slice(i, i + BATCH), run);
}
function saveBatch(games: GameInput[], run: number) {
  db.tx(() => {
    for (const game of games) {
      const before = db.get("SELECT id, title FROM games WHERE shop = ? AND object_id = ?", game.shop, game.objectId);
      const year = game.released ? new Date(game.released * 1000).getUTCFullYear() : null;
      const { id } = db.get<{ id: number }>(
        `INSERT INTO games (shop, object_id, title, norm, platform, released, year, popularity, rating, achievements, deck, adult,
           description, developers, publishers, genres, assets, screenshots, seen)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (shop, object_id) DO UPDATE SET title = excluded.title, norm = excluded.norm, platform = excluded.platform,
           released = excluded.released, year = excluded.year, popularity = excluded.popularity, rating = excluded.rating,
           achievements = excluded.achievements, deck = excluded.deck, adult = excluded.adult, description = excluded.description,
           developers = excluded.developers, publishers = excluded.publishers, genres = excluded.genres, assets = excluded.assets,
           screenshots = excluded.screenshots, seen = excluded.seen
         RETURNING id`,
        game.shop, game.objectId, game.title, normalizeTitle(game.title), game.platform ?? null, game.released ?? null, year,
        game.popularity ?? 0, game.rating ?? null, game.achievements ? 1 : 0, game.deck ?? 0, game.adult && !config.includeAdult ? 1 : 0,
        game.description ?? null, JSON.stringify(game.developers ?? []), JSON.stringify(game.publishers ?? []),
        JSON.stringify(game.genres ?? []), JSON.stringify(game.assets ?? {}), JSON.stringify(game.screenshots ?? []), run,
      )!;
      if (before?.title !== game.title) {
        if (before) db.run("DELETE FROM games_fts WHERE rowid = ?", id);
        db.run("INSERT INTO games_fts (rowid, title) VALUES (?, ?)", id, game.title);
      }
      if (before) db.run("DELETE FROM labels WHERE game_id = ?", id);
      const label = (kind: string, names: (string | number)[]) => {
        for (const name of names) db.run("INSERT OR IGNORE INTO labels VALUES (?, ?, ?)", kind, String(name), id);
      };
      label("developer", game.developers ?? []);
      label("publisher", game.publishers ?? []);
      label("genre", game.genres ?? []);
      label("tag", game.tags ?? []);
    }
  });
}

/** Forgets the games of `shop` a complete sync didn't see. */
export function forgetUnseen(shop: string, run: number) {
  db.tx(() => {
    db.run("DELETE FROM games_fts WHERE rowid IN (SELECT id FROM games WHERE shop = ? AND seen < ?)", shop, run);
    db.run("DELETE FROM games WHERE shop = ? AND seen < ?", shop, run);
  });
}

export const findGame = (shop: string, objectId: string) =>
  db.get("SELECT * FROM games WHERE shop = ? AND object_id = ?", shop, objectId);

const STEAM = "https://shared.steamstatic.com/store_item_assets/";

/** The app's `ShopAssets` of a row, without its download sources. */
export function assetsOf(game: Row) {
  const stored = parseJson<Record<string, string>>(game.assets, {});
  const base = { objectId: game.object_id as string, shop: game.shop as string, title: game.title as string };
  if (game.shop !== "steam") {
    const other = otherImages(game.object_id);
    const image = (name?: string) => (name && launchboxUp() ? `https://images.launchbox-app.com/${name}` : null);
    const cover = image(stored.cover) ?? other.cover ?? null;
    const shot = image(stored.shot) ?? other.shot ?? null;
    const hero = image(stored.hero) ?? shot;
    return {
      ...base, iconUrl: cover, coverImageUrl: cover, libraryImageUrl: shot ?? hero ?? cover,
      libraryHeroImageUrl: hero, logoImageUrl: image(stored.logo) ?? other.logo ?? null, logoPosition: null,
    };
  }
  const format = stored.format ?? `steam/apps/${game.object_id}/\${FILENAME}`;
  const url = (file: string) => STEAM + format.replace("${FILENAME}", file);
  return {
    ...base,
    iconUrl: stored.icon
      ? `https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/${game.object_id}/${stored.icon}.jpg`
      : null,
    libraryHeroImageUrl: url(stored.hero ?? "library_hero.jpg"),
    libraryImageUrl: url(stored.header ?? "header.jpg"),
    coverImageUrl: url(stored.cover ?? stored.header ?? "library_600x900_2x.jpg"),
    logoImageUrl: `${STEAM}steam/apps/${game.object_id}/logo.png`,
    logoPosition: null,
  };
}

export function screenshotsOf(game: Row): string[] {
  if (launchboxUp()) {
    const names = parseJson<string[]>(game.screenshots, []);
    if (names.length) return names.map((name) => `https://images.launchbox-app.com/${name}`);
  }
  const { shot } = otherImages(game.object_id);
  return shot ? [shot] : [];
}

/** The names of the given sources that list each game. */
export function sourceNames(gameIds: number[], sourceIds: string[]): Map<number, string[]> {
  const names = new Map<number, string[]>();
  if (gameIds.length === 0 || sourceIds.length === 0) return names;
  const rows = db.all(
    `SELECT DISTINCT r.game_id, s.name FROM repacks r JOIN sources s ON s.id = r.source_id
     WHERE r.game_id IN (SELECT value FROM json_each(?)) AND r.source_id IN (SELECT value FROM json_each(?))`,
    JSON.stringify(gameIds), JSON.stringify(sourceIds),
  );
  for (const row of rows) names.set(row.game_id, [...(names.get(row.game_id) ?? []), row.name]);
  return names;
}

/** Rows as the cards of the home page and the catalogue. */
export function cards(games: Row[], sourceIds: string[]) {
  const names = sourceNames(games.map((g) => g.id), sourceIds);
  return games.map((game) => ({
    id: String(game.id),
    ...assetsOf(game),
    platform: game.platform,
    genres: parseJson<string[]>(game.genres, []),
    description: game.description,
    releaseYear: game.year,
    downloadSources: names.get(game.id) ?? [],
  }));
}

/** FTS5 terms: every word, each as a prefix. */
function matchExpression(title: string) {
  const words = title.normalize("NFKC").match(/[\p{L}\p{N}]+/gu) ?? [];
  return words.slice(0, 12).map((word) => `"${word}"*`).join(" ");
}

export interface Search {
  title?: string;
  shop: string;
  sortBy?: string;
  sortOrder?: string;
  tags?: number[];
  genres?: string[];
  developers?: string[];
  publishers?: string[];
  platforms?: string[];
  fingerprints?: string[];
  /** Only these, as `shop:objectId`: what the app's download sources list. */
  games?: string[];
  deck?: string[];
  year?: { gte?: number; lte?: number };
  take: number;
  skip: number;
}

const DECK: Record<string, number> = { unsupported: 1, playable: 2, verified: 3 };

export function search(query: Search): { games: Row[]; count: number } {
  const where = ["g.shop = ?"];
  const args: any[] = [query.shop];
  where.push("g.adult = 0");
  const title = (query.title ?? "").trim();
  if (title) {
    const expression = matchExpression(title);
    if (!expression) return { games: [], count: 0 };
    where.push("g.id IN (SELECT rowid FROM games_fts WHERE games_fts MATCH ?)");
    args.push(expression);
  }
  // Tags and genres narrow down together; the other lists are "any of".
  const any = (kind: string, names: string[] = []) => {
    if (names.length === 0) return;
    where.push("g.id IN (SELECT game_id FROM labels WHERE kind = ? AND name IN (SELECT value FROM json_each(?)))");
    args.push(kind, JSON.stringify(names));
  };
  const all = (kind: string, names: (string | number)[] = []) => names.forEach((name) => any(kind, [String(name)]));
  all("tag", query.tags);
  all("genre", query.genres);
  any("developer", query.developers);
  any("publisher", query.publishers);
  if (query.platforms?.length) {
    where.push("g.platform IN (SELECT value FROM json_each(?))");
    args.push(JSON.stringify(query.platforms));
  }
  if (query.fingerprints?.length) {
    where.push(`g.id IN (SELECT r.game_id FROM repacks r JOIN sources s ON s.id = r.source_id
      WHERE r.game_id IS NOT NULL AND s.fingerprint IN (SELECT value FROM json_each(?)))`);
    args.push(JSON.stringify(query.fingerprints));
  }
  if (query.games) {
    const own = `${query.shop}:`;
    where.push("g.object_id IN (SELECT value FROM json_each(?))");
    args.push(JSON.stringify(query.games.filter((game) => game.startsWith(own)).map((game) => game.slice(own.length))));
  }
  const deck = (query.deck ?? []).map((name) => DECK[name]).filter((value) => value !== undefined);
  if (deck.length) {
    where.push("g.deck IN (SELECT value FROM json_each(?))");
    args.push(JSON.stringify(deck));
  }
  if (Number.isInteger(query.year?.gte)) {
    where.push("g.year >= ?");
    args.push(query.year!.gte);
  }
  if (Number.isInteger(query.year?.lte)) {
    where.push("g.year <= ?");
    args.push(query.year!.lte);
  }
  const direction = query.sortOrder === "asc" ? "ASC" : "DESC";
  const sorts: Record<string, string> = {
    alphabetical: `g.norm ${direction}`,
    releaseDate: `g.released ${direction} NULLS LAST`,
    hydraScore: `g.rating ${direction} NULLS LAST`,
  };
  const order: string[] = [];
  const orderArgs: any[] = [];
  const sort = sorts[query.sortBy ?? ""];
  if (sort) order.push(sort);
  else if (title) {
    // The game that has exactly this name first, then those that start with it.
    const norm = normalizeTitle(title);
    order.push("g.norm = ? DESC", "substr(g.norm, 1, ?) = ? DESC");
    orderArgs.push(norm, norm.length, norm);
  }
  order.push(`g.popularity ${sort ? "DESC" : direction}`, "g.id");
  const condition = where.join(" AND ");
  const { count } = db.get<{ count: number }>(`SELECT COUNT(*) AS count FROM games g WHERE ${condition}`, ...args)!;
  // The ids first, from the indexes alone: the rows are wide, a page of them is few
  const ids = db.all(
    `SELECT g.id FROM games g WHERE ${condition} ORDER BY ${order.join(", ")} LIMIT ? OFFSET ?`,
    ...args, ...orderArgs, query.take, query.skip,
  );
  return { games: ids.map(({ id }) => db.get("SELECT * FROM games WHERE id = ?", id)!), count };
}

/** The best known games that share the most of a game's tags (genres, on a console). */
export function similarGames(game: Row): number[] {
  const kind = game.shop === "steam" ? "tag" : "genre";
  return db.all(
    `WITH candidates AS (SELECT id, popularity FROM games WHERE shop = ? AND adult = 0 AND id <> ? ${game.platform ? "AND platform = ?" : ""} ORDER BY popularity DESC LIMIT 3000)
     SELECT c.id FROM candidates c JOIN labels l ON l.game_id = c.id AND l.kind = ?
     WHERE l.name IN (SELECT name FROM labels WHERE game_id = ? AND kind = ?) GROUP BY c.id ORDER BY COUNT(*) DESC, c.popularity DESC LIMIT 30`,
    game.shop, game.id, ...(game.platform ? [game.platform] : []), kind, game.id, kind,
  ).map((row) => row.id);
}

/** Below this many reviews or votes, a studio stays out of the filter lists: they would hold a hundred thousand names. */
const KNOWN: Record<string, number> = { steam: 20, launchbox: 1 };
const FILTERS = [["genre", "launchbox"], ["developer", "launchbox"], ["publisher", "launchbox"], ["developer", "steam"], ["publisher", "steam"]] as const;

/** Slow to gather: the import does it once, the filters read it. */
export function gatherFilters() {
  for (const [kind, shop] of FILTERS) {
    keep(`names:${kind}:${shop}`, db.all(
      "SELECT DISTINCT l.name FROM labels l WHERE l.kind = ? AND l.game_id IN (SELECT id FROM games WHERE shop = ? AND adult = 0 AND popularity >= ?) ORDER BY l.name COLLATE NOCASE",
      kind, shop, kind === "genre" ? 0 : KNOWN[shop],
    ).map((row) => row.name));
  }
}
export const filterNames = (kind: string, shop: string) => cached<string[]>(`names:${kind}:${shop}`) ?? [];

// ---- small cached answers from other sites

export function cached<T>(key: string, maxAgeMs = Infinity): T | undefined {
  const row = db.get("SELECT value, at FROM cache WHERE key = ?", key);
  return row && row.at + maxAgeMs > Date.now() ? parseJson<T | undefined>(row.value, undefined) : undefined;
}
export function keep(key: string, value: unknown) {
  db.run("INSERT OR REPLACE INTO cache VALUES (?, ?, ?)", key, JSON.stringify(value), Date.now());
}

export const forget = (key: string) => db.run("DELETE FROM cache WHERE key = ?", key);

const running = new Map<string, Promise<any>>();
/** The kept answer while it is fresh, else `load`'s; an old one when `load` fails. */
export async function remember<T>(key: string, maxAgeMs: number, load: () => Promise<T>): Promise<T> {
  const fresh = cached<T>(key, maxAgeMs);
  if (fresh !== undefined) return fresh;
  let pending = running.get(key);
  if (!pending) {
    pending = load()
      .then((value) => (keep(key, value), value))
      .finally(() => running.delete(key));
    running.set(key, pending);
  }
  try {
    return await pending;
  } catch (error) {
    const old = cached<T>(key);
    if (old !== undefined) return old;
    throw error;
  }
}
