// Puts a copy of main.db back, while the server is stopped:
//   node src/restore.ts main-2026-12-23.db
// It never opens the database in use through db.ts: that one may be what is
// broken. The devices stay signed in: today's sessions go into the copy, or
// the app would sign out, which empties its library.

import { copyFileSync, existsSync, renameSync, rmSync } from "node:fs";
import { basename, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { pathToFileURL } from "node:url";
import { config } from "./config.ts";

const quote = (name: string) => `"${name.replaceAll('"', '""')}"`;

function keepSessions(current: string, copy: DatabaseSync) {
  if (!existsSync(current)) return;
  let old: DatabaseSync | undefined;
  try {
    old = new DatabaseSync(current);
    const rows = old.prepare("SELECT * FROM sessions").all();
    const known = new Set(copy.prepare("SELECT id FROM users").all().map((row) => row.id));
    for (const row of rows) {
      if (!known.has(row.user_id)) continue;
      const names = Object.keys(row);
      copy.prepare(`INSERT OR REPLACE INTO sessions (${names.map(quote).join(", ")}) VALUES (${names.map(() => "?").join(", ")})`).run(...Object.values(row));
    }
  } catch (error) {
    console.error(`The sessions couldn't be kept: ${error}`);
  } finally {
    old?.close();
  }
}

/** `name` is one of the files in `backups`. The database it replaces stays there, as `before-restore.db`. */
export function restore(name: string, dataDir = config.dataDir) {
  const backup = join(dataDir, "backups", basename(name));
  if (!/^(main-\d{4}-\d\d-\d\d|before-restore)\.db$/.test(name) || !existsSync(backup)) throw new Error("restore/unknown");
  const current = join(dataDir, "main.db");
  const next = join(dataDir, "main.db.restoring");
  for (const end of ["", "-wal", "-shm"]) rmSync(next + end, { force: true });
  copyFileSync(backup, next);
  const copy = new DatabaseSync(next);
  try {
    if (copy.prepare("PRAGMA quick_check").get()?.quick_check !== "ok") throw new Error("restore/damaged");
    copy.prepare("SELECT value FROM meta WHERE key = 'server-id'").get();
    keepSessions(current, copy);
  } catch (error) {
    copy.close();
    rmSync(next, { force: true });
    throw error instanceof Error && error.message.startsWith("restore/") ? error : new Error("restore/damaged");
  }
  copy.close();
  // What only its log holds goes into the file first; a broken one is kept as it is
  if (existsSync(current)) {
    const old = new DatabaseSync(current);
    try {
      old.exec("PRAGMA wal_checkpoint(TRUNCATE)");
    } catch {
    } finally {
      old.close();
    }
    const kept = join(dataDir, "backups", "before-restore.db");
    rmSync(kept, { force: true });
    renameSync(current, kept);
  }
  for (const end of ["-wal", "-shm"]) rmSync(current + end, { force: true });
  renameSync(next, current);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    restore(process.argv[2] ?? "");
    console.log("Restored. The database it replaced is backups/before-restore.db");
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exit(1);
  }
}
