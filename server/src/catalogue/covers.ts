// A second source of console covers: libretro's thumbnails, on GitHub, named
// after each disc or cartridge. It fills what LaunchBox lacks, and stands in
// for it while its image server is down.

import { catalogue as db } from "../db.ts";
import { log, logError, normalizeTitle } from "../util.ts";

const OWNER = "libretro-thumbnails";
const REPOS: Record<string, string> = {
  "Sony Playstation": "Sony_-_PlayStation", "Sony Playstation 2": "Sony_-_PlayStation_2", "Sony Playstation 3": "Sony_-_PlayStation_3",
  "Sony Playstation 4": "Sony_-_PlayStation_4", "Sony PSP": "Sony_-_PlayStation_Portable", "Nintendo GameCube": "Nintendo_-_GameCube",
  "Nintendo Wii": "Nintendo_-_Wii", "Nintendo Entertainment System": "Nintendo_-_Nintendo_Entertainment_System",
  "Super Nintendo Entertainment System": "Nintendo_-_Super_Nintendo_Entertainment_System", "Nintendo 64": "Nintendo_-_Nintendo_64",
  "Nintendo Game Boy": "Nintendo_-_Game_Boy", "Nintendo Game Boy Color": "Nintendo_-_Game_Boy_Color",
  "Nintendo Game Boy Advance": "Nintendo_-_Game_Boy_Advance",
};
const FOLDERS = { cover: "Named_Boxarts", shot: "Named_Snaps", logo: "Named_Logos" } as const;
export type Slot = keyof typeof FOLDERS;

const REGIONS = ["USA", "World", "Europe", "France", "Australia", "Japan"];
/** The best region first; prototypes and hacks last. */
function rank(name: string) {
  const region = REGIONS.findIndex((wanted) => new RegExp(`\\([^)]*\\b${wanted}\\b`).test(name));
  return (region < 0 ? REGIONS.length : region) + (/\((?:Beta|Demo|Proto|Sample|Hack|Unl|Pirate|Aftermarket|Disc [2-9])/i.test(name) ? 20 : 0);
}
/** Titles on both sides without what a file name can't hold: libretro writes `_` for `&`, `:`, `/`… */
const key = (title: string) => normalizeTitle(title.replace(/[&_]/g, " "));

/** The best file for each title. */
export function pickFiles(names: string[]): Map<string, string> {
  const best = new Map<string, string>();
  for (const name of names) {
    if (!name.endsWith(".png")) continue;
    const title = key(name.slice(0, -4).replace(/\s*[([].*$/, ""));
    const before = best.get(title);
    if (title && (before === undefined || rank(name) < rank(before))) best.set(title, name);
  }
  return best;
}

/** GitHub answers 60 calls an hour without an account; all the consoles take 52. */
class RateLimited extends Error {}

async function tree(repo: string, ref: string) {
  const response = await fetch(`https://api.github.com/repos/${OWNER}/${repo}/git/trees/${ref}`, {
    signal: AbortSignal.timeout(60_000), headers: { "User-Agent": "marelle-server", Accept: "application/vnd.github+json" },
  });
  if (response.status === 403 || response.status === 429) throw new RateLimited("api.github.com asks to wait");
  if (!response.ok) throw new Error(`api.github.com answered ${response.status}`);
  return ((await response.json()) as { tree: { path: string; type: string; mode: string; sha: string }[] }).tree;
}

export async function syncCovers() {
  let count = 0;
  let failed: unknown;
  for (const [platform, repo] of Object.entries(REPOS)) {
    try {
      const root = await tree(repo, "master");
      const files = {} as Record<Slot, Map<string, string>>;
      for (const [slot, folder] of Object.entries(FOLDERS) as [Slot, string][]) {
        const found = root.find((entry) => entry.path === folder && entry.type === "tree");
        // Links (120000) hold the name of another file, not a picture
        files[slot] = pickFiles(found ? (await tree(repo, found.sha)).filter((entry) => entry.mode !== "120000").map((entry) => entry.path) : []);
      }
      const games = db.all("SELECT object_id, title FROM games WHERE shop = 'launchbox' AND platform = ?", platform);
      db.tx(() => {
        for (const game of games) {
          const [cover, shot, logo] = (Object.keys(FOLDERS) as Slot[]).map((slot) => files[slot].get(key(game.title)) ?? null);
          if (!cover && !shot && !logo) db.run("DELETE FROM covers WHERE object_id = ?", game.object_id);
          else {
            db.run("INSERT OR REPLACE INTO covers VALUES (?, ?, ?, ?, ?)", game.object_id, repo, cover, shot, logo);
            if (cover) count++;
          }
        }
      });
    } catch (error) {
      // The consoles done are kept; the job runs again later for the rest
      if (error instanceof RateLimited) throw error;
      failed = error;
      logError(`Catalogue: ${platform} covers`, error);
    }
  }
  if (count === 0) throw failed ?? new Error("no console game yet");
  return count;
}

/** libretro's pictures of a console game. */
export function otherImages(objectId: string): Partial<Record<Slot, string>> {
  const row = db.get("SELECT * FROM covers WHERE object_id = ?", objectId);
  if (!row) return {};
  const url = (slot: Slot) => row[slot] && `https://raw.githubusercontent.com/${OWNER}/${row.repo}/master/${FOLDERS[slot]}/${encodeURIComponent(row[slot])}`;
  return Object.fromEntries((Object.keys(FOLDERS) as Slot[]).map((slot) => [slot, url(slot)]).filter(([, value]) => value));
}

// ---- is LaunchBox's image server up?

let up = true;
export const launchboxUp = () => up;
export const setLaunchboxUp = (value: boolean) => (up = value);

/** Asks for a few covers it must have; down when none comes. */
export async function checkLaunchbox() {
  const rows = db.all("SELECT json_extract(assets, '$.cover') AS cover FROM games WHERE shop = 'launchbox' AND assets LIKE '%\"cover\"%' ORDER BY popularity DESC LIMIT 3");
  if (rows.length === 0) return;
  const answers = await Promise.all(rows.map((row) =>
    fetch(`https://images.launchbox-app.com/${encodeURIComponent(row.cover)}`, { method: "HEAD", signal: AbortSignal.timeout(15_000), headers: { "User-Agent": "marelle-server" } })
      .then((response) => response.ok, () => false)));
  const now = answers.some(Boolean);
  if (now !== up) log(`LaunchBox images: ${now ? "back" : "down, covers come from libretro"}`);
  up = now;
}
