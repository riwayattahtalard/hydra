// The catalogue's titles, which the app matches its download sources against,
// on the user's own computer: JSON compressed with zstd, in Hydra's format.

import { createHash } from "node:crypto";
import { createWriteStream, readdirSync } from "node:fs";
import { readFile, rename, rm } from "node:fs/promises";
import { join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { createZstdCompress } from "node:zlib";
import { config } from "../config.ts";
import { catalogue as db } from "../db.ts";
import { shortId } from "../util.ts";
import { cached, keep } from "./games.ts";

/** The app's name for each of LaunchBox's platforms. */
const PLATFORM_KEYS: Record<string, string> = {
  "Sony Playstation": "ps1", "Sony Playstation 2": "ps2", "Sony Playstation 3": "ps3", "Sony Playstation 4": "ps4", "Sony PSP": "psp",
  "Nintendo Entertainment System": "nes", "Super Nintendo Entertainment System": "snes", "Nintendo 64": "n64",
  "Nintendo GameCube": "gamecube", "Nintendo Wii": "wii",
  "Nintendo Game Boy": "gb", "Nintendo Game Boy Color": "gbc", "Nintendo Game Boy Advance": "gba",
};
const ROWS_PER_CHUNK = 2000;

/** Written piece by piece: the whole text is too much for a small Raspberry Pi. */
function* document(): Generator<string> {
  function* list(rows: Iterable<unknown>) {
    let chunk = "[";
    let count = 0;
    for (const row of rows) {
      chunk += (count === 0 ? "" : ",") + JSON.stringify(row);
      count += 1;
      if (count % ROWS_PER_CHUNK !== 0) continue;
      yield chunk;
      chunk = "";
    }
    yield `${chunk}]`;
  }
  const names = (kind: string, id: number) =>
    db.all(kind === "serial" ? "SELECT DISTINCT shown AS name FROM roms WHERE kind = ? AND game_id = ? ORDER BY shown" : "SELECT name FROM labels WHERE kind = ? AND game_id = ? ORDER BY name", kind, id)
      .map((row) => row.name as string);
  function* steam() {
    // [id, title, English title, group]: titles are in English here, and no
    // game is tied to another store's page
    for (const row of db.raw.prepare("SELECT object_id, title FROM games WHERE shop = 'steam' ORDER BY object_id").iterate() as Iterable<any>) yield [row.object_id, row.title, null, 0];
  }
  function* console(platform: string) {
    for (const row of db.all("SELECT id, object_id, title FROM games WHERE shop = 'launchbox' AND platform = ? ORDER BY object_id", platform)) {
      yield [row.object_id, row.title, names("alternate", row.id), names("serial", row.id)];
    }
  }
  yield '{"steam":';
  yield* list(steam());
  yield ',"epic":[],"launchbox":{';
  let first = true;
  for (const [platform, key] of Object.entries(PLATFORM_KEYS)) {
    yield `${first ? "" : ","}"${key}":`;
    first = false;
    yield* list(console(platform));
  }
  yield "}}";
}

const fileOf = (tag: string) => join(config.dataDir, `titles-${tag}.zst`);

/** After the catalogue changed. Each content has its own file: Windows can't replace one that is being read. */
export async function writeTitles(): Promise<string> {
  const hash = createHash("sha256");
  const part = join(config.dataDir, `titles-${shortId()}.part`);
  function* hashed() {
    for (const chunk of document()) {
      hash.update(chunk);
      yield chunk;
    }
  }
  try {
    await pipeline(Readable.from(hashed()), createZstdCompress(), createWriteStream(part));
    const tag = hash.digest("hex").slice(0, 24);
    await rename(part, fileOf(tag));
    keep("titles", tag);
    for (const name of readdirSync(config.dataDir)) {
      if (/^titles-\w+\.zst$/.test(name) && name !== `titles-${tag}.zst`) await rm(join(config.dataDir, name), { force: true }).catch(() => {});
    }
    return tag;
  } finally {
    await rm(part, { force: true });
  }
}

let writing: Promise<string> | null = null;
export async function titles(known: string | undefined): Promise<{ tag: string; bytes: Buffer | null }> {
  const kept = cached<string>("titles");
  if (kept && known === `"${kept}"`) return { tag: kept, bytes: null };
  const bytes = kept ? await readFile(fileOf(kept)).catch(() => null) : null;
  if (kept && bytes) return { tag: kept, bytes };
  const tag = await (writing ??= writeTitles().finally(() => (writing = null)));
  return { tag, bytes: await readFile(fileOf(tag)) };
}
