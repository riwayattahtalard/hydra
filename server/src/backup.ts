// One copy of main.db a day, the last 7 kept, in `backups` of the data
// folder. The Pi's timer and the server of a PC both make them; putting one
// back is `restore.ts`, on a server that is stopped.

import { existsSync, mkdirSync, readdirSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { config } from "./config.ts";
import { db } from "./db.ts";

export const BACKUPS = join(config.dataDir, "backups");
const KEPT = 7;
const NAME = /^main-\d{4}-\d\d-\d\d\.db$/;

/** The copies in `folder`, oldest first. */
export const backupsIn = (folder: string) => (existsSync(folder) ? readdirSync(folder) : []).filter((name) => NAME.test(name)).sort();

/** Today's copy, unless it is there already. Its path. */
export function backupDaily(folder = BACKUPS, day = new Date().toISOString().slice(0, 10)): string {
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const file = join(folder, `main-${day}.db`);
  if (!existsSync(file)) {
    rmSync(`${file}.part`, { force: true });
    db.run("VACUUM INTO ?", `${file}.part`);
    renameSync(`${file}.part`, file);
  }
  for (const name of backupsIn(folder).slice(0, -KEPT)) rmSync(join(folder, name));
  return file;
}
