// Removes the files nothing points at any more: replaced saves, uploads that
// never finished, old images. Only files older than a day. What a copy of the
// database still points at stays too, or putting it back would find holes.

import { existsSync } from "node:fs";
import { readdir, rm, stat } from "node:fs/promises";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { BACKUPS, backupsIn } from "./backup.ts";
import { config } from "./config.ts";
import { db, type Row } from "./db.ts";
import { FILE_KINDS } from "./files.ts";
import { log, logError, parseJson } from "./util.ts";

const DAY = 24 * 60 * 60 * 1000;

function filesOfBackups(used: Set<string>) {
  for (const name of [...backupsIn(BACKUPS), "before-restore.db"]) {
    const path = join(BACKUPS, name);
    if (!existsSync(path)) continue;
    let copy: DatabaseSync | undefined;
    try {
      const open = (copy = new DatabaseSync(path, { readOnly: true }));
      usedFiles({ all: (sql) => open.prepare(sql).all() as Row[] }, used);
    } catch (error) {
      logError(`Files of ${name}`, error);
    } finally {
      copy?.close();
    }
  }
}

function usedFiles(db: { all(sql: string): Row[] }, used = new Set<string>()): Set<string> {
  const image = (stored: string | null | undefined) => stored?.startsWith("file:") && used.add(stored.slice(5));
  for (const user of db.all("SELECT profile_image, background_image FROM users")) {
    image(user.profile_image);
    image(user.background_image);
  }
  for (const row of db.all("SELECT artwork FROM library WHERE artwork <> '{}'")) Object.values(parseJson<Record<string, string>>(row.artwork, {})).forEach(image);
  const manifests = `SELECT user_id, manifest FROM snapshots
    UNION ALL SELECT s.user_id, h.manifest FROM snapshot_history h JOIN snapshots s ON s.id = h.snapshot_id
    UNION ALL SELECT user_id, manifest FROM pending_snapshots WHERE expires_at > ${Date.now()}`;
  for (const row of db.all(manifests)) {
    // A manifest that can't be read must never empty the store
    for (const file of JSON.parse(row.manifest).files) used.add(`saves/${row.user_id}/${file.hash}`);
  }
  for (const row of db.all("SELECT file, details FROM emulation_saves")) {
    if (row.file) used.add(row.file);
    const { pending } = parseJson<{ pending?: string }>(row.details, {});
    if (pending) used.add(pending);
  }
  for (const row of db.all("SELECT files FROM support_messages WHERE files <> '[]' UNION ALL SELECT files FROM feedback WHERE files <> '[]'")) {
    for (const file of JSON.parse(row.files)) used.add(file.key);
  }
  for (const row of db.all(`SELECT image AS file FROM screenshots UNION ALL SELECT thumbnail FROM screenshots UNION ALL SELECT image FROM souvenirs
    UNION ALL SELECT file FROM chat_files`)) used.add(row.file);
  return used;
}

export async function cleanUp(minAge = DAY) {
  // Uploads that never finished
  db.run("DELETE FROM screenshots WHERE done = 0 AND created_at < ?", Date.now() - minAge);
  db.run("DELETE FROM chat_files WHERE seq IS NULL AND created_at < ?", Date.now() - minAge);
  const used = usedFiles(db);
  filesOfBackups(used);
  let removed = 0;
  for (const kind of FILE_KINDS) {
    const root = join(config.dataDir, "files", kind);
    for (const user of await readdir(root).catch(() => [] as string[])) {
      for (const name of await readdir(join(root, user)).catch(() => [] as string[])) {
        const path = join(root, user, name);
        if (used.has(`${kind}/${user}/${name}`)) continue;
        const info = await stat(path).catch(() => null);
        if (!info?.isFile() || Date.now() - info.mtimeMs < minAge) continue;
        await rm(path, { force: true });
        removed++;
      }
    }
  }
  if (removed) log(`Cleanup: ${removed} unused files removed`);
  return removed;
}
