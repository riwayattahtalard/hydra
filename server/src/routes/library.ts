import { requireUser } from "../auth.ts";
import { giveBadges } from "../badges.ts";
import { db, type Row } from "../db.ts";
import { removeFile, reserveImage, storedImage } from "../files.ts";
import { ApiError, list, route, skip, str, take, type Ctx } from "../http.ts";
import { achievementsOf, ensureGame, findRow, gameAssets, requireRow, resolveRows, userGames } from "../library.ts";
import { card, findUser, friendIds } from "../people.ts";
import { playing, publish } from "../realtime.ts";
import { longId, nowIso, parseJson } from "../util.ts";
import { keepSouvenirs } from "./souvenirs.ts";

const GAMES = "/profile/games";
const ONE = `${GAMES}/:shop/:objectId`;
const MAX_SECONDS = 100 * 365 * 24 * 3600;

const seconds = (value: unknown) => {
  const number = Number(value ?? 0);
  return Number.isFinite(number) ? Math.min(MAX_SECONDS, Math.max(0, Math.trunc(number))) : 0;
};
/** A date as the app sends it, or null. A clock ahead of time doesn't make a game "played tomorrow". */
function date(value: unknown): string | null {
  const time = typeof value === "string" || typeof value === "number" ? new Date(value).getTime() : NaN;
  return Number.isFinite(time) && time > 0 ? new Date(Math.min(time, Date.now())).toISOString() : null;
}
const later = (a: string | null, b: string | null) => (!a || (b && b > a) ? b : a);

const row = async (ctx: Ctx, userId: string, shop: string, objectId: string) =>
  userGames(ctx.base, userId, await resolveRows([requireRow(userId, shop, objectId)]))[0];

function add(userId: string, input: Row) {
  const shop = str(input?.shop, "game/bad-shop", 30);
  const objectId = str(input?.objectId === undefined ? undefined : String(input.objectId), "game/bad-object-id", 200);
  if (shop === "custom") throw new ApiError(400, "game/bad-shop");
  const time = seconds(Number(input.playTimeInMilliseconds ?? 0) / 1000);
  const played = date(input.lastTimePlayed);
  const known = findRow(userId, shop, objectId);
  if (known) {
    // Added again, from another computer: keep the longest time and the last date
    db.run(
      "UPDATE library SET play_time = CASE WHEN manual_play_time THEN play_time ELSE MAX(play_time, ?) END, last_played = ?, favorite = MAX(favorite, ?), pinned_at = COALESCE(pinned_at, ?), source = 'hydra' WHERE id = ?",
      time, later(known.last_played, played), input.isFavorite === true ? 1 : 0, input.isPinned === true ? nowIso() : null, known.id,
    );
  } else {
    db.run(
      "INSERT INTO library (id, user_id, shop, object_id, play_time, last_played, favorite, pinned_at, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
      longId(), userId, shop, objectId, time, played, input.isFavorite === true ? 1 : 0, input.isPinned === true ? nowIso() : null, nowIso(),
    );
  }
  setStatus(findRow(userId, shop, objectId)!, input.playStatus, input.playStatusAt);
  return { shop, objectId };
}

const STATUSES = ["todo", "playing", "finished", "abandoned", "none"];
/** The latest choice wins: another computer may send an old one after a time offline. */
function setStatus(game: Row, status: unknown, at: unknown) {
  if (!STATUSES.includes(status as string)) return false;
  const when = date(at) ?? nowIso();
  if (!game.play_status_at || when >= game.play_status_at) db.run("UPDATE library SET play_status = ?, play_status_at = ? WHERE id = ?", status, when, game.id);
  return true;
}

/** `shop=` picks one shop; without it, every shop but the classics. */
function rows(ctx: Ctx, userId: string, hidden: boolean): Row[] {
  const shops = list(ctx, "shop");
  const filter = shops.length ? "shop IN (SELECT value FROM json_each(?))" : "shop <> 'launchbox'";
  return db.all(
    `SELECT * FROM library WHERE user_id = ? AND ${hidden ? "(hidden = 1 OR concealed = 1)" : "hidden = 0 AND concealed = 0"} AND ${filter} ORDER BY created_at, id`,
    userId, ...(shops.length ? [JSON.stringify(shops)] : []),
  );
}

route("GET", GAMES, async (ctx) => {
  const userId = requireUser(ctx);
  const all = rows(ctx, userId, false);
  const delta = ctx.query.has("updatedSince");
  const from = delta ? Math.max(0, Number(ctx.query.get("cursor")) || 0) : skip(ctx);
  const size = take(ctx, 100);
  const games = userGames(ctx.base, userId, await resolveRows(all.slice(from, from + size)));
  if (!delta) return games;
  const next = from + size;
  return { games, removed: [], total: all.length, syncedAt: nowIso(), nextCursor: next < all.length ? String(next) : null };
});
route("GET", `${GAMES}/hidden`, async (ctx) => {
  const userId = requireUser(ctx);
  return userGames(ctx.base, userId, await resolveRows(rows(ctx, userId, true).slice(skip(ctx), skip(ctx) + take(ctx, 100))));
});
route("POST", GAMES, async (ctx) => {
  const userId = requireUser(ctx);
  const { shop, objectId } = add(userId, await ctx.json());
  return row(ctx, userId, shop, objectId);
});
route("POST", `${GAMES}/batch`, async (ctx) => {
  const userId = requireUser(ctx);
  const items = await ctx.json();
  if (!Array.isArray(items) || items.length > 1000) throw new ApiError(400, "request/bad-body");
  const added = db.tx(() => items.map((item) => add(userId, item)));
  const found = added.map(({ shop, objectId }) => findRow(userId, shop, objectId)!);
  return userGames(ctx.base, userId, await resolveRows(found));
});

// ---- collections (before the `:shop/:objectId` routes, whose shape they share)

const COLLECTIONS = `${GAMES}/collections`;
const collection = (row: Row) => ({
  id: row.id, name: row.name, gamesCount: db.get("SELECT COUNT(*) AS n FROM collection_games WHERE collection_id = ?", row.id)!.n,
});
function requireCollection(userId: string, id: string | undefined) {
  const found = db.get("SELECT * FROM collections WHERE id = ? AND user_id = ?", id, userId);
  if (!found) throw new ApiError(404, "game/collection-not-found");
  return found;
}
function collectionName(userId: string, value: unknown, except = "") {
  const name = str(value, "game/collection-name-required", 60);
  if (db.get("SELECT 1 FROM collections WHERE user_id = ? AND name = ? AND id <> ?", userId, name, except)) {
    throw new ApiError(409, "game/collection-name-already-in-use");
  }
  return name;
}
route("GET", COLLECTIONS, (ctx) => db.all("SELECT * FROM collections WHERE user_id = ? ORDER BY created_at", requireUser(ctx)).map(collection));
route("POST", COLLECTIONS, async (ctx) => {
  const userId = requireUser(ctx);
  const name = collectionName(userId, (await ctx.json()).name);
  if (db.get("SELECT COUNT(*) AS n FROM collections WHERE user_id = ?", userId)!.n >= 200) throw new ApiError(400, "game/collection-limit-reached");
  const id = longId();
  db.run("INSERT INTO collections VALUES (?, ?, ?, ?)", id, userId, name, Date.now());
  return collection({ id, name });
});
route("PUT", `${COLLECTIONS}/:id`, async (ctx) => {
  const userId = requireUser(ctx);
  const { id } = requireCollection(userId, ctx.params.id);
  const name = collectionName(userId, (await ctx.json()).name, id);
  db.run("UPDATE collections SET name = ? WHERE id = ?", name, id);
  return collection({ id, name });
});
route("DELETE", `${COLLECTIONS}/:id`, (ctx) => {
  db.run("DELETE FROM collections WHERE id = ?", requireCollection(requireUser(ctx), ctx.params.id).id);
  return {};
});
route("PUT", `${COLLECTIONS}/:id/order`, async (ctx) => {
  const userId = requireUser(ctx);
  const { id } = requireCollection(userId, ctx.params.id);
  const { games } = await ctx.json();
  if (!Array.isArray(games)) throw new ApiError(400, "request/bad-body");
  db.tx(() => {
    db.run("UPDATE collection_games SET position = NULL WHERE collection_id = ?", id);
    games.forEach((game: Row, position: number) => {
      const found = findRow(userId, String(game?.shop), String(game?.objectId));
      if (found) db.run("UPDATE collection_games SET position = ? WHERE collection_id = ? AND library_id = ?", position, id, found.id);
    });
  });
  return {};
});

// ---- achievements

route("PUT", `${GAMES}/achievements`, async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const game = db.get("SELECT * FROM library WHERE id = ? AND user_id = ?", String(body.id ?? ""), userId);
  if (!game) throw new ApiError(404, "game/not-found");
  if (!Array.isArray(body.achievements) || body.achievements.length > 20_000) throw new ApiError(400, "request/bad-body");
  db.tx(() => {
    for (const entry of body.achievements) {
      if (typeof entry?.name !== "string" || !entry.name || entry.name.length > 300) continue;
      const time = seconds(Number(entry.unlockTime) / 1000) * 1000 || Date.now();
      // The first time it was unlocked is the one that counts
      db.run(
        `INSERT INTO unlocks (user_id, shop, object_id, name, unlock_time, hardcore_time) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET unlock_time = MIN(unlock_time, excluded.unlock_time),
           hardcore_time = COALESCE(MIN(hardcore_time, excluded.hardcore_time), hardcore_time, excluded.hardcore_time), origin = ''`,
        userId, game.shop, game.object_id, entry.name, time, entry.hardcore === true ? time : null,
      );
    }
  });
  void achievementsOf(game.shop, game.object_id, "en").catch(() => {});
  const souvenirs = await keepSouvenirs(userId, game, body.souvenirs);
  giveBadges(userId);
  const all = db.all("SELECT name, unlock_time FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ?", userId, game.shop, game.object_id);
  return { shop: game.shop, objectId: game.object_id, achievements: all.map((entry) => ({ name: entry.name, unlockTime: entry.unlock_time })), souvenirs };
});
route("DELETE", `${GAMES}/achievements/:id`, (ctx) => {
  const userId = requireUser(ctx);
  const game = db.get("SELECT * FROM library WHERE id = ? AND user_id = ?", ctx.params.id, userId);
  if (!game) throw new ApiError(404, "game/not-found");
  db.run("DELETE FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ?", userId, game.shop, game.object_id);
  return {};
});
route("GET", "/profile/achievements/combined", (ctx) => (requireUser(ctx), { achievements: [] }));

// ---- one game

route("GET", ONE, (ctx) => row(ctx, requireUser(ctx), ctx.params.shop!, ctx.params.objectId!));
route("PUT", ONE, async (ctx) => {
  const userId = requireUser(ctx);
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  const body = await ctx.json();
  let game = findRow(userId, shop, objectId);
  if (!game) {
    add(userId, { shop, objectId });
    game = findRow(userId, shop, objectId)!;
  }
  const delta = Math.min(seconds(body.playTimeDeltaInSeconds), 7 * 24 * 3600);
  // Played, but counted by Steam or Epic: it belongs to the day, not to the total
  const elsewhere = Math.min(seconds(body.accountPlayTimeDeltaInSeconds), 7 * 24 * 3600);
  const played = date(body.lastTimePlayed);
  db.tx(() => {
    db.run("UPDATE library SET play_time = play_time + ?, last_played = ?, source = CASE WHEN ? THEN 'hydra' ELSE source END WHERE id = ?", delta, later(game.last_played, played), delta > 0 || played ? 1 : 0, game.id);
    if (delta || elsewhere) {
      db.run(
        `INSERT INTO play_days (user_id, day, shop, object_id, seconds, account_seconds) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET seconds = seconds + excluded.seconds, account_seconds = account_seconds + excluded.account_seconds`,
        userId, (played ?? nowIso()).slice(0, 10), shop, objectId, delta + elsewhere, elsewhere,
      );
    }
  });
  if (delta || elsewhere) giveBadges(userId);
  // A late report (sent after a time offline) is not somebody playing now
  const started = played !== null && Date.now() - Date.parse(played) < 5 * 60_000 && playing(userId, shop, objectId);
  if (started) {
    db.run(
      "INSERT INTO play_days (user_id, day, shop, object_id, seconds, sessions) VALUES (?, ?, ?, ?, 0, 1) ON CONFLICT DO UPDATE SET sessions = sessions + 1",
      userId, played.slice(0, 10), shop, objectId,
    );
  }
  if (started && !game.hidden && !game.concealed) {
    await ensureGame(shop, objectId);
    const user = findUser(userId)!;
    if (user.profile_visibility !== "PRIVATE") {
      const { displayName, profileImageUrl } = card(ctx.base, user);
      for (const friend of friendIds(userId)) publish(friend, "friendGameSession", { displayName, profileImageUrl, gameTitle: gameAssets(shop, objectId, game.title).title });
    }
  }
  return row(ctx, userId, shop, objectId);
});
route("DELETE", `${GAMES}/:id`, async (ctx) => {
  const userId = requireUser(ctx);
  const game = db.get("SELECT * FROM library WHERE id = ? AND user_id = ?", ctx.params.id, userId);
  if (!game) throw new ApiError(404, "game/not-found");
  db.tx(() => {
    db.run("DELETE FROM library WHERE id = ?", game.id);
    db.run("DELETE FROM imports WHERE user_id = ? AND provider = ? AND object_id = ?", userId, game.shop, game.object_id);
  });
  return {};
});

function change(path: string, method: string, sql: string, answer: (game: Row) => object = () => ({})) {
  route(method, `${ONE}/${path}`, (ctx) => {
    const { id } = requireRow(requireUser(ctx), ctx.params.shop!, ctx.params.objectId!);
    db.run(`UPDATE library SET ${sql} WHERE id = ?`, ...(sql.includes("?") ? [nowIso()] : []), id);
    return answer(db.get("SELECT * FROM library WHERE id = ?", id)!);
  });
}
const privacy = (game: Row) => ({ isHiddenFromOthers: game.hidden === 1, isConcealed: game.concealed === 1 });
change("favorite", "PUT", "favorite = 1");
change("unfavorite", "PUT", "favorite = 0");
change("pin", "PUT", "pinned_at = ?", (game) => ({ pinnedDate: game.pinned_at }));
change("unpin", "PUT", "pinned_at = NULL");
change("hide", "PUT", "hidden = 1", privacy);
change("hide", "DELETE", "hidden = 0", privacy);
change("conceal", "PUT", "concealed = 1", privacy);
change("conceal", "DELETE", "concealed = 0", privacy);

route("PUT", `${ONE}/status`, async (ctx) => {
  const game = requireRow(requireUser(ctx), ctx.params.shop!, ctx.params.objectId!);
  const { status, at } = await ctx.json();
  if (!setStatus(game, status, at)) throw new ApiError(400, "game/bad-status");
  return {};
});
route("PUT", `${ONE}/collection`, async (ctx) => {
  const userId = requireUser(ctx);
  const game = requireRow(userId, ctx.params.shop!, ctx.params.objectId!);
  const { collectionIds } = await ctx.json();
  if (!Array.isArray(collectionIds)) throw new ApiError(400, "request/bad-body");
  const ids = collectionIds.map((id) => requireCollection(userId, String(id)).id as string);
  db.tx(() => {
    db.run("DELETE FROM collection_games WHERE library_id = ? AND collection_id NOT IN (SELECT value FROM json_each(?))", game.id, JSON.stringify(ids));
    for (const id of ids) db.run("INSERT OR IGNORE INTO collection_games VALUES (?, ?, NULL)", id, game.id);
  });
  return row(ctx, userId, game.shop, game.object_id);
});
route("PUT", `${ONE}/playtime`, async (ctx) => {
  const userId = requireUser(ctx);
  const game = requireRow(userId, ctx.params.shop!, ctx.params.objectId!);
  db.run("UPDATE library SET play_time = ?, manual_play_time = 1, source = 'hydra' WHERE id = ?", seconds((await ctx.json()).playTimeInSeconds), game.id);
  return row(ctx, userId, game.shop, game.object_id);
});
route("DELETE", `${ONE}/playtime`, (ctx) => {
  const userId = requireUser(ctx);
  const game = requireRow(userId, ctx.params.shop!, ctx.params.objectId!);
  // Back to what was really counted here
  const counted = db.get("SELECT COALESCE(SUM(seconds - account_seconds), 0) AS n FROM play_days WHERE user_id = ? AND shop = ? AND object_id = ?", userId, game.shop, game.object_id)!.n;
  db.run("UPDATE library SET play_time = ?, manual_play_time = 0 WHERE id = ?", counted, game.id);
  return row(ctx, userId, game.shop, game.object_id);
});

const KINDS = ["grids", "heroes", "logos", "icons"];
async function setArtwork(ctx: Ctx, url: unknown) {
  const userId = requireUser(ctx);
  const game = requireRow(userId, ctx.params.shop!, ctx.params.objectId!);
  const kind = ctx.params.kind!;
  if (!KINDS.includes(kind)) throw new ApiError(400, "artwork/bad-kind");
  const artwork = parseJson<Record<string, string>>(game.artwork, {});
  const before = artwork[kind];
  const now = storedImage(userId, url);
  if (now) artwork[kind] = now;
  else delete artwork[kind];
  db.run("UPDATE library SET artwork = ? WHERE id = ?", JSON.stringify(artwork), game.id);
  if (before && before !== now && before.startsWith("file:")) await removeFile(before.slice(5));
  return {};
}
route("PUT", `${ONE}/artwork/:kind`, async (ctx) => setArtwork(ctx, (await ctx.json()).url));
route("DELETE", `${ONE}/artwork/:kind`, (ctx) => setArtwork(ctx, null));
route("POST", `${ONE}/artwork/:kind/upload-url`, async (ctx) => {
  const userId = requireUser(ctx);
  requireRow(userId, ctx.params.shop!, ctx.params.objectId!);
  const body = await ctx.json();
  const { presignedUrl, url } = await reserveImage(ctx, userId, body.imageExt, body.imageLength, 25 * 1024 * 1024);
  return { presignedUrl, imageUrl: url };
});
