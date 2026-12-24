// Console games, from LaunchBox's public metadata, and the ids of their discs
// and cartridges (serials, CRC32), from libretro's database.

import { createReadStream, createWriteStream } from "node:fs";
import { open, rm } from "node:fs/promises";
import { join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { createInflateRaw } from "node:zlib";
import { config } from "../config.ts";
import { catalogue as db } from "../db.ts";
import { logError, normalizeTitle } from "../util.ts";
import { forgetUnseen, saveGames, type GameInput } from "./games.ts";

const METADATA = "https://gamesdb.launchbox-app.com/Metadata.zip";
const DATS = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat";

/** LaunchBox's platforms the app emulates, and libretro's file for each. */
export const PLATFORMS: Record<string, string | null> = {
  "Sony Playstation": "redump/Sony - PlayStation",
  "Sony Playstation 2": "redump/Sony - PlayStation 2",
  "Sony Playstation 3": "redump/Sony - PlayStation 3",
  "Sony Playstation 4": null,
  "Sony PSP": "redump/Sony - PlayStation Portable",
  "Nintendo GameCube": "redump/Nintendo - GameCube",
  "Nintendo Wii": "redump/Nintendo - Wii",
  "Nintendo Entertainment System": "no-intro/Nintendo - Nintendo Entertainment System",
  "Super Nintendo Entertainment System": "no-intro/Nintendo - Super Nintendo Entertainment System",
  "Nintendo 64": "no-intro/Nintendo - Nintendo 64",
  "Nintendo Game Boy": "no-intro/Nintendo - Game Boy",
  "Nintendo Game Boy Color": "no-intro/Nintendo - Game Boy Color",
  "Nintendo Game Boy Advance": "no-intro/Nintendo - Game Boy Advance",
};

const ENTITIES: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };
const decode = (text: string) =>
  text.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(\w+));/gi, (whole, hex, dec, name) => {
    const code = hex ? parseInt(hex, 16) : dec ? Number(dec) : 0;
    return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : (ENTITIES[name] ?? whole);
  });
export const field = (block: string, name: string) => {
  const start = block.indexOf(`<${name}>`);
  if (start < 0) return "";
  const from = start + name.length + 2;
  const text = decode(block.slice(from, block.indexOf(`</${name}>`, from))).trim();
  // A copy: a slice keeps the whole piece of file it comes from in memory,
  // which adds up to the whole file, more than a small Raspberry Pi has
  return Buffer.from(text).toString();
};

/** Yields the wanted elements of a big flat XML file as text. */
export async function* elements(chunks: AsyncIterable<string>, wanted: string[]): AsyncGenerator<[string, string]> {
  const opening = new RegExp(`<(${wanted.join("|")})>`, "g");
  let buffer = "";
  for await (const chunk of chunks) {
    buffer += chunk;
    let used = 0;
    for (;;) {
      opening.lastIndex = used;
      const found = opening.exec(buffer);
      if (!found) {
        // Keep the end: an opening tag may be cut in two
        used = Math.max(used, buffer.length - 40);
        break;
      }
      const end = buffer.indexOf(`</${found[1]}>`, opening.lastIndex);
      if (end < 0) {
        used = found.index;
        break;
      }
      yield [found[1]!, buffer.slice(opening.lastIndex, end)];
      used = end;
    }
    buffer = buffer.slice(used);
  }
}

/** One file of a zip archive, as text chunks. */
async function readZipEntry(path: string, wanted: string): Promise<AsyncIterable<string>> {
  const file = await open(path, "r");
  try {
    const { size } = await file.stat();
    const tail = Buffer.alloc(Math.min(size, 66_000));
    await file.read(tail, 0, tail.length, size - tail.length);
    const end = tail.lastIndexOf(Buffer.from([0x50, 0x4b, 5, 6]));
    if (end < 0) throw new Error("not a zip archive");
    const directory = Buffer.alloc(tail.readUInt32LE(end + 12));
    await file.read(directory, 0, directory.length, tail.readUInt32LE(end + 16));
    for (let at = 0; at + 46 <= directory.length; ) {
      const nameLength = directory.readUInt16LE(at + 28);
      const name = directory.toString("utf8", at + 46, at + 46 + nameLength);
      if (name === wanted) {
        const local = Buffer.alloc(30);
        const offset = directory.readUInt32LE(at + 42);
        await file.read(local, 0, 30, offset);
        const start = offset + 30 + local.readUInt16LE(26) + local.readUInt16LE(28);
        const packed = createReadStream(path, { start, end: start + directory.readUInt32LE(at + 20) - 1 });
        const inflate = createInflateRaw();
        packed.on("error", (error) => inflate.destroy(error));
        return packed.pipe(inflate).setEncoding("utf8");
      }
      at += 46 + nameLength + directory.readUInt16LE(at + 30) + directory.readUInt16LE(at + 32);
    }
    throw new Error(`${wanted} is not in the archive`);
  } finally {
    await file.close();
  }
}

const IMAGES: Record<string, string> = {
  "Box - Front": "cover", "Fanart - Background": "hero", "Clear Logo": "logo", "Screenshot - Gameplay": "shot",
};
const SHOTS = 8;

export async function readMetadata(chunks: AsyncIterable<string>) {
  const games = new Map<string, GameInput>();
  const alternates: [id: string, name: string][] = [];
  const chosen = new Map<string, number>();
  for await (const [kind, block] of elements(chunks, ["Game", "GameAlternateName", "GameImage"])) {
    const id = field(block, "DatabaseID");
    if (kind === "Game") {
      const platform = field(block, "Platform");
      const title = field(block, "Name");
      if (!(platform in PLATFORMS) || !id || !title) continue;
      const date = Date.parse(field(block, "ReleaseDate") || (field(block, "ReleaseYear") ? `${field(block, "ReleaseYear")}-01-01` : ""));
      const split = (name: string) => [...new Set(field(block, name).split(";").map((part) => part.trim()).filter(Boolean))];
      games.set(id, {
        shop: "launchbox", objectId: id, title, platform,
        released: Number.isFinite(date) ? Math.floor(date / 1000) : null,
        popularity: Number(field(block, "CommunityRatingCount")) || 0,
        rating: (Number(field(block, "CommunityRating")) || 0) * 20 || null,
        description: field(block, "Overview") || null,
        developers: split("Developer"), publishers: split("Publisher"), genres: split("Genres"),
        assets: {}, screenshots: [],
      });
      continue;
    }
    const game = games.get(id);
    if (!game) continue;
    if (kind === "GameAlternateName") {
      alternates.push([id, field(block, "AlternateName")]);
      continue;
    }
    const type = field(block, "Type");
    const slot = IMAGES[type];
    if (!slot) continue;
    const name = field(block, "FileName");
    if (slot === "shot" && game.screenshots!.length < SHOTS) game.screenshots!.push(name);
    // Any region's image, but North America's when there is one. Then a JPEG:
    // a scanned box as PNG weighs up to 12 MB
    const worth = (field(block, "Region") === "North America" ? 2 : 0) + (slot !== "logo" && /\.jpe?g$/i.test(name) ? 1 : 0);
    if (worth > (chosen.get(`${id} ${slot}`) ?? -1)) {
      chosen.set(`${id} ${slot}`, worth);
      game.assets![slot] = name;
    }
  }
  return { games, alternates };
}

async function download(url: string, path: string) {
  const response = await fetch(url, { signal: AbortSignal.timeout(30 * 60_000), headers: { "User-Agent": "marelle-server" } });
  if (!response.ok || !response.body) throw new Error(`${new URL(url).host} answered ${response.status}`);
  await pipeline(Readable.fromWeb(response.body as any), createWriteStream(path));
}

export async function syncLaunchbox() {
  const archive = join(config.dataDir, "launchbox.zip");
  try {
    await download(METADATA, archive);
    const { games, alternates } = await readMetadata(await readZipEntry(archive, "Metadata.xml"));
    if (games.size < 1000) throw new Error(`only ${games.size} games read`);
    const run = Date.now();
    const all = [...games.values()];
    for (let i = 0; i < all.length; i += 500) saveGames(all.slice(i, i + 500), run);
    forgetUnseen("launchbox", run);
    saveAlternates(alternates);
    await syncRoms(alternates);
    return games.size;
  } finally {
    await rm(archive, { force: true });
  }
}

/** The other names of the games, for the titles the app matches its sources with. */
export function saveAlternates(alternates: [id: string, name: string][]) {
  db.tx(() => {
    for (const [id, name] of alternates) {
      if (name) db.run("INSERT OR IGNORE INTO labels SELECT 'alternate', ?, id FROM games WHERE shop = 'launchbox' AND object_id = ?", name, id);
    }
  });
}

/** A disc's serial as the emulators write it: `SLUS-01234`, or the four letters of a GameCube / Wii disc. */
export function serialKey(raw: string): string {
  const nintendo = /^(?:DL-)?(?:DOL|RVL)-([A-Z0-9]{4})\b/.exec(raw.toUpperCase());
  return nintendo ? nintendo[1]! : raw.toUpperCase().replace(/[^A-Z0-9]/g, "");
}

export function* readDat(text: string): Generator<{ title: string; serials: string[]; crcs: string[] }> {
  for (const block of text.split(/^game \(/m).slice(1)) {
    const name = /^\s*name "(.*)"/m.exec(block)?.[1];
    if (!name) continue;
    const serials = [...block.matchAll(/\bserial "([^"]+)"/g)].flatMap((found) => found[1]!.split(/[,/]/).map((part) => part.trim()));
    const crcs = [...block.matchAll(/\bcrc ([0-9A-Fa-f]{8})\b/g)].map((found) => found[1]!.toUpperCase());
    yield { title: name.replace(/\s*[([].*$/, ""), serials: [...new Set(serials.filter(Boolean))], crcs: [...new Set(crcs)] };
  }
}

async function syncRoms(alternates: [string, string][]) {
  const alternateIds = new Map<string, string[]>();
  for (const [id, name] of alternates) alternateIds.set(normalizeTitle(name), [...(alternateIds.get(normalizeTitle(name)) ?? []), id]);
  for (const [platform, dat] of Object.entries(PLATFORMS)) {
    if (!dat) continue;
    try {
      const response = await fetch(`${DATS}/${encodeURI(dat)}.dat`, { signal: AbortSignal.timeout(60_000) });
      if (!response.ok) throw new Error(`answered ${response.status}`);
      const text = await response.text();
      const ids = new Map<string, number>();
      const byObject = new Map<string, number>();
      for (const row of db.all("SELECT id, object_id, norm FROM games WHERE shop = 'launchbox' AND platform = ? ORDER BY popularity", platform)) {
        ids.set(row.norm, row.id);
        byObject.set(row.object_id, row.id);
      }
      for (const [name, objects] of alternateIds) {
        if (ids.has(name)) continue;
        const id = objects.map((object) => byObject.get(object)).find((found) => found !== undefined);
        if (id !== undefined) ids.set(name, id);
      }
      db.tx(() => {
        db.run("DELETE FROM roms WHERE platform = ?", platform);
        for (const rom of readDat(text)) {
          const id = ids.get(normalizeTitle(rom.title)) ?? ids.get(normalizeTitle(rom.title.replace(/ - /g, " ")));
          if (id === undefined) continue;
          const add = (kind: string, value: string, shown: string) =>
            db.run("INSERT OR IGNORE INTO roms VALUES (?, ?, ?, ?, ?)", kind, value, platform, shown, id);
          for (const serial of rom.serials) add("serial", serialKey(serial), serial);
          if (dat.startsWith("no-intro/")) for (const crc of rom.crcs) add("crc", crc, crc);
        }
      });
    } catch (error) {
      logError(`Catalogue: ${platform} ROM ids`, error);
    }
  }
}
