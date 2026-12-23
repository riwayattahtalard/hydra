// RetroAchievements: which of its games is a console game of the catalogue,
// its achievements, and what a linked user unlocked. Reading it takes a Web
// API key: a user's own for their progress, any linked one for a game's list.

import { cached, findGame, keep, remember } from "./catalogue/games.ts";
import { open } from "./auth.ts";
import { giveBadges } from "./badges.ts";
import { db, type Row } from "./db.ts";
import { ApiError } from "./http.ts";
import type { Achievement } from "./library.ts";
import { linkOf } from "./imports.ts";
import { logError, normalizeTitle, sleep } from "./util.ts";

const SITE = "https://retroachievements.org";
const MEDIA = "https://media.retroachievements.org/Badge";
const DAY = 24 * 60 * 60 * 1000;
const CONSOLES: Record<string, number> = {
  "Sony Playstation": 12, "Sony Playstation 2": 21, "Sony PSP": 41, "Nintendo GameCube": 16, "Nintendo Wii": 19, "Nintendo Entertainment System": 7,
  "Super Nintendo Entertainment System": 3, "Nintendo 64": 2, "Nintendo Game Boy": 4, "Nintendo Game Boy Color": 6, "Nintendo Game Boy Advance": 5,
};

export async function ask<T = Row>(method: string, key: string, query: Record<string, string>): Promise<T> {
  const answer = await fetch(`${SITE}/API/API_${method}.php?${new URLSearchParams({ ...query, y: key })}`, { signal: AbortSignal.timeout(60_000), headers: { Accept: "application/json" } });
  if (answer.status === 401 || answer.status === 403) throw new ApiError(401, "profile/retroachievements-invalid-web-api-key");
  if (!answer.ok) throw new Error(`retroachievements.org answered ${answer.status}`);
  return (await answer.json()) as T;
}
/** Whether the site refuses this password. Any other trouble is not a refusal. */
export async function wrongPassword(username: string, password: string): Promise<boolean> {
  try {
    const answer = await fetch(`${SITE}/dorequest.php`, { method: "POST", body: new URLSearchParams({ r: "login2", u: username, p: password }), signal: AbortSignal.timeout(20_000) });
    const body = (await answer.json()) as Row;
    return body.Success === false && /credential|password/i.test(`${body.Code} ${body.Error}`);
  } catch {
    return false;
  }
}

const accounts = () => db.all("SELECT * FROM links WHERE provider = 'retroachievements' AND status = 'active'");
const keyOf = (row: Row | undefined) => (row?.secret ? open(row.secret) : null);
const anyKey = () => accounts().map(keyOf).find((key) => key !== null) ?? null;

/** Titles as both sites may write them: "~Hack~", "Name | Other name". */
const titles = (title: string) => title.replace(/~[^~]*~/g, "").split("|").map((part) => normalizeTitle(part.replace(/\[[^\]]*\]/g, ""))).filter(Boolean);

/** RetroAchievements' id of a console game, or null. */
export async function raGameOf(objectId: string): Promise<number | null> {
  const game = findGame("launchbox", objectId);
  const console = CONSOLES[game?.platform ?? ""];
  if (!game || !console) return null;
  const key = anyKey();
  const read = async () => {
    const list: Record<string, number> = {};
    for (const row of await ask<Row[]>("GetGameList", key!, { i: String(console), f: "1" })) {
      // Hacks and prototypes don't take the place of the game itself
      const main = !/~/.test(String(row.Title));
      for (const title of titles(String(row.Title))) if (main || !(title in list)) list[title] = Number(row.ID);
    }
    return list;
  };
  const name = `ra-games:${console}`;
  const list = key ? await remember(name, 7 * DAY, read) : cached<Record<string, number>>(name);
  return list?.[normalizeTitle(game.title)] ?? null;
}

/** A console game's achievements, or none. Names are RetroAchievements' ids, as in the app. */
export async function raAchievements(objectId: string): Promise<Achievement[]> {
  const all = await listOf(objectId);
  if (all.length) keep(`points:launchbox:${objectId}`, Object.fromEntries(all.map((entry) => [entry.name, entry.points])));
  return all;
}
async function listOf(objectId: string): Promise<Achievement[]> {
  const id = await raGameOf(objectId);
  const key = anyKey();
  if (!id) return [];
  const name = `ra-game:${id}`;
  if (!key) return cached<Achievement[]>(name) ?? [];
  return remember<Achievement[]>(name, 7 * DAY, async () => {
    const game = await ask("GetGameExtended", key, { i: String(id) });
    const players = Number(game.NumDistinctPlayers ?? game.NumDistinctPlayersCasual) || 0;
    return (Object.values(game.Achievements ?? {}) as Row[])
      .sort((a, b) => Number(a.DisplayOrder) - Number(b.DisplayOrder) || Number(a.ID) - Number(b.ID))
      .map((entry) => ({
        name: String(entry.ID), displayName: String(entry.Title ?? entry.ID), description: String(entry.Description ?? ""), hidden: false,
        icon: `${MEDIA}/${entry.BadgeName}.png`, icongray: `${MEDIA}/${entry.BadgeName}_lock.png`, points: Number(entry.Points) || 0,
        globalUnlockPercentage: players ? Math.round((1000 * Number(entry.NumAwarded || 0)) / players) / 10 : null,
      }));
  });
}

const time = (date: unknown) => (typeof date === "string" && date ? Date.parse(`${date.replace(" ", "T")}Z`) || null : null);
/** Takes in what the user unlocked in one game. */
export async function syncProgress(userId: string, objectId: string) {
  const row = linkOf(userId, "retroachievements");
  const key = keyOf(row);
  if (!row || !key || !db.get("SELECT 1 FROM library WHERE user_id = ? AND shop = 'launchbox' AND object_id = ?", userId, objectId)) return;
  const id = await raGameOf(objectId);
  if (!id) return;
  let progress: Row;
  try {
    progress = await ask("GetGameInfoAndUserProgress", key, { g: String(id), u: row.name });
  } catch (error) {
    if (error instanceof ApiError) db.run("UPDATE links SET status = 'invalid_credentials' WHERE user_id = ? AND provider = 'retroachievements'", userId);
    throw error;
  }
  // Unlinked meanwhile
  if (linkOf(userId, "retroachievements")?.id !== row.id) return;
  db.tx(() => {
    for (const entry of Object.values(progress.Achievements ?? {}) as Row[]) {
      const hard = time(entry.DateEarnedHardcore);
      const at = time(entry.DateEarned) ?? hard;
      if (!at) continue;
      db.run(
        `INSERT INTO unlocks (user_id, shop, object_id, name, unlock_time, hardcore_time, origin) VALUES (?, 'launchbox', ?, ?, ?, ?, 'retroachievements')
         ON CONFLICT DO UPDATE SET unlock_time = MIN(unlock_time, excluded.unlock_time), hardcore_time = COALESCE(hardcore_time, excluded.hardcore_time), origin = 'retroachievements'`,
        userId, objectId, String(entry.ID), at, hard,
      );
    }
  });
  giveBadges(userId);
  await raAchievements(objectId);
}
/** Every console game of the library, one by one, when an account is linked. */
export async function syncLibrary(userId: string) {
  for (const row of db.all("SELECT object_id FROM library WHERE user_id = ? AND shop = 'launchbox'", userId)) {
    if (linkOf(userId, "retroachievements")?.status !== "active") return;
    try {
      if (!(await raGameOf(row.object_id))) continue;
      await syncProgress(userId, row.object_id);
    } catch (error) {
      logError("RetroAchievements", error);
    }
    await sleep(1000);
  }
}
