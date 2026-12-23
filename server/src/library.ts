// The rows of a library, and the catalogue facts they need.

import { fetchAchievements, fetchItems, toGame } from "./catalogue/steam.ts";
import { executablesOf } from "./catalogue/executables.ts";
import { assetsOf, cached, findGame, keep, remember, saveGames } from "./catalogue/games.ts";
import { catalogue, db, type Row } from "./db.ts";
import { publicImage } from "./files.ts";
import { ApiError } from "./http.ts";
import { linkOf } from "./imports.ts";
import { raAchievements } from "./retroachievements.ts";
import { logError, normalizeTitle, parseJson } from "./util.ts";

// ---- games the catalogue doesn't hold yet (new, or no longer sold)

const missing = new Map<string, number>();

export async function ensureGames(games: { shop: string; objectId: string }[]) {
  const wanted = [...new Set(games.filter((game) => game.shop === "steam" && /^\d{1,10}$/.test(game.objectId)).map((game) => game.objectId))]
    .filter((id) => (missing.get(id) ?? 0) < Date.now() && !findGame("steam", id));
  for (let i = 0; i < wanted.length; i += 50) {
    const ids = wanted.slice(i, i + 50);
    try {
      saveGames((await fetchItems(ids)).map(toGame).filter((game) => game !== null), Date.now());
    } catch (error) {
      logError("Steam games", error);
    }
    if (missing.size > 10_000) missing.clear();
    for (const id of ids) if (!findGame("steam", id)) missing.set(id, Date.now() + 60 * 60 * 1000);
  }
}
export async function ensureGame(shop: string, objectId: string): Promise<Row | undefined> {
  const known = findGame(shop, objectId);
  if (known || shop !== "steam") return known;
  await ensureGames([{ shop, objectId }]);
  return findGame(shop, objectId);
}

export function gameAssets(shop: string, objectId: string, title: string | null = null) {
  const game = findGame(shop, objectId);
  if (game) return assetsOf(game);
  if (shop === "epic" && title) {
    // Epic's store has no open image list: the same game's pictures at Steam
    const twin = catalogue.get("SELECT * FROM games WHERE shop = 'steam' AND adult = 0 AND norm = ? ORDER BY popularity DESC LIMIT 1", normalizeTitle(title));
    if (twin) return { ...assetsOf(twin), objectId, shop, title };
  }
  return {
    objectId, shop, title: title ?? objectId, iconUrl: null, coverImageUrl: null, libraryImageUrl: null,
    libraryHeroImageUrl: null, logoImageUrl: null, logoPosition: null,
  };
}

// ---- achievements

export interface Achievement {
  name: string; displayName: string; description: string; icon: string; icongray: string; hidden: boolean;
  globalUnlockPercentage: number | null; points: number;
}
const DAY = 24 * 60 * 60 * 1000;

/** A game's achievements: Steam's in `language`, a console game's from RetroAchievements. */
export async function achievementsOf(shop: string, objectId: string, language: string | null): Promise<Achievement[]> {
  if (shop === "launchbox") {
    return raAchievements(objectId).catch((error) => {
      logError("RetroAchievements", error);
      return [];
    });
  }
  if (shop !== "steam" || !/^\d{1,10}$/.test(objectId)) return [];
  const locale = (language ?? "en").toLowerCase().split(/[-_]/)[0]!.slice(0, 3);
  const all = await remember<Achievement[]>(`achievements:${objectId}:${locale}`, 7 * DAY, () => fetchAchievements(objectId, locale));
  const points = Object.fromEntries(all.map((entry) => [entry.name.toUpperCase(), entry.points]));
  if (cached(`points:${objectId}`, DAY) === undefined) keep(`points:${objectId}`, points);
  return all;
}
const pointsOf = (shop: string, objectId: string) =>
  cached<Record<string, number>>(shop === "steam" ? `points:${objectId}` : `points:${shop}:${objectId}`);

const queue = new Set<string>();
let warming = false;
/** Learns the achievements of library games in the background, one by one. */
function warm(objectId: string) {
  if (queue.size > 5000) return;
  queue.add(objectId);
  if (warming) return;
  warming = true;
  void (async () => {
    for (const id of queue) {
      await achievementsOf("steam", id, "en").catch(() => keep(`points:${id}`, {}));
      queue.delete(id);
      await new Promise((done) => setTimeout(done, 300));
    }
    warming = false;
  })();
}

// ---- rows

export const findRow = (userId: string, shop: string, objectId: string) =>
  db.get("SELECT * FROM library WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId);
export function requireRow(userId: string, shop: string, objectId: string): Row {
  const row = findRow(userId, shop, objectId);
  if (!row) throw new ApiError(404, "game/not-found");
  return row;
}

function unlockedOf(userId: string, rows: Row[]) {
  const unlocked = new Map<string, string[]>();
  const add = (row: Row) => {
    const key = `${row.shop}:${row.object_id}`;
    const names = unlocked.get(key);
    if (names) names.push(row.name);
    else unlocked.set(key, [row.name]);
  };
  if (rows.length > 20) db.all("SELECT shop, object_id, name FROM unlocks WHERE user_id = ?", userId).forEach(add);
  else {
    for (const row of rows) {
      db.all("SELECT shop, object_id, name FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ?", userId, row.shop, row.object_id).forEach(add);
    }
  }
  return unlocked;
}

/** Library rows as the app's `UserGame`. */
export function userGames(base: string, userId: string, rows: Row[]) {
  const unlocked = unlockedOf(userId, rows);
  const collections = new Map<string, { id: string; position: number | null }[]>();
  for (const row of db.all(
    "SELECT cg.* FROM collection_games cg JOIN collections c ON c.id = cg.collection_id WHERE c.user_id = ?", userId,
  )) collections.set(row.library_id, [...(collections.get(row.library_id) ?? []), { id: row.collection_id, position: row.position }]);
  const linked = new Set(db.all("SELECT provider FROM links WHERE user_id = ? AND active = 1", userId).map((row) => row.provider as string));
  return rows.map((row) => {
    const imported = db.get("SELECT * FROM imports WHERE user_id = ? AND provider = ? AND object_id = ?", userId, row.shop, row.object_id);
    const active = imported !== undefined && linked.has(row.shop);
    const names = unlocked.get(`${row.shop}:${row.object_id}`) ?? [];
    const game = findGame(row.shop, row.object_id);
    const points = pointsOf(row.shop, row.object_id);
    if (points === undefined && row.shop === "steam" && (game?.achievements || names.length)) warm(row.object_id);
    const art = parseJson<Record<string, string>>(row.artwork, {});
    const inCollections = collections.get(row.id) ?? [];
    return {
      ...gameAssets(row.shop, row.object_id, row.title),
      id: row.id as string,
      platform: game?.platform ?? null,
      playTimeInSeconds: (row.play_time + row.import_time) as number,
      runtimeByPlatform: { hydra: row.play_time, steam: row.shop === "steam" ? row.import_time : 0, epic: row.shop === "epic" ? row.import_time : 0 },
      lastTimePlayed: [row.last_played, row.import_last].filter(Boolean).sort().at(-1) ?? null,
      createdAt: row.created_at,
      isFavorite: row.favorite === 1,
      isPinned: row.pinned_at !== null,
      playStatus: row.play_status as string | null,
      playStatusAt: row.play_status_at as string | null,
      pinnedDate: row.pinned_at,
      isHiddenFromOthers: row.hidden === 1,
      isConcealed: row.concealed === 1,
      hasManuallyUpdatedPlaytime: row.manual_play_time === 1,
      collectionIds: inCollections.map((entry) => entry.id),
      collectionPositions: Object.fromEntries(inCollections.filter((entry) => entry.position !== null).map((entry) => [entry.id, entry.position])),
      achievementCount: points ? Object.keys(points).length : names.length,
      unlockedAchievementCount: names.length,
      achievementsPointsEarnedSum: names.reduce((sum, name) => sum + (points?.[name.toUpperCase()] ?? 0), 0),
      customIconUrl: publicImage(base, art.icons),
      customLogoImageUrl: publicImage(base, art.logos),
      customLibraryHeroImageUrl: publicImage(base, art.heroes),
      customLibraryImageUrl: publicImage(base, art.grids),
      downloadSources: [],
      source: row.source as string,
      hasActiveSteamImport: active && row.shop === "steam",
      hasActiveEpicImport: active && row.shop === "epic",
      ...(active && row.shop === "epic" ? { epicImport: { connectionId: linkOf(userId, "epic")!.id, artifactIds: [], ...parseJson<Row>(imported.details, {}) } } : {}),
      executables: row.shop === "steam" ? executablesOf(row.object_id) : { windows: [], linux: [] },
    };
  });
}

/** Keeps the titles found, so rows stay readable while the catalogue downloads again. */
export async function resolveRows(rows: Row[]): Promise<Row[]> {
  await ensureGames(rows.filter((row) => !findGame(row.shop, row.object_id)).map((row) => ({ shop: row.shop, objectId: row.object_id })));
  for (const row of rows) {
    if (row.title) continue;
    const title = findGame(row.shop, row.object_id)?.title;
    if (title) db.run("UPDATE library SET title = ? WHERE id = ?", (row.title = title), row.id);
  }
  return rows;
}
