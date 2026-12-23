import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import test from "node:test";
import assert from "node:assert/strict";
import { account, db } from "./setup.ts";
import { BACKUPS, backupDaily, backupsIn } from "../src/backup.ts";
import { cleanUp } from "../src/cleanup.ts";
import { config } from "../src/config.ts";
import { restore } from "../src/restore.ts";

test("seven days are kept, one copy a day", () => {
  for (let day = 10; day < 20; day++) backupDaily(BACKUPS, `2026-01-${day}`);
  const names = backupsIn(BACKUPS);
  assert.equal(names.length, 7);
  assert.equal(names[0], "main-2026-01-13.db");
  for (const name of names) rmSync(join(BACKUPS, name));
});

test("a copy comes back, with the sessions of today", async () => {
  const who = await account("backed");
  db.run("DELETE FROM sessions WHERE user_id = ?", who.id);
  db.run("INSERT INTO sessions VALUES ('old', ?, 1, 1)", who.id);
  const dir = mkdtempSync(join(tmpdir(), "marelle-restore-"));
  mkdirSync(join(dir, "backups"));
  const copied = backupDaily(join(dir, "backups"), "2026-02-01");
  // Later: another session, another account, a new name
  copyFileSync(copied, join(dir, "main.db"));
  const later = new DatabaseSync(join(dir, "main.db"));
  later.exec("PRAGMA journal_mode = WAL");
  later.prepare("INSERT INTO sessions VALUES ('new', ?, 2, 2)").run(who.id);
  later.prepare("UPDATE users SET display_name = 'Changed' WHERE id = ?").run(who.id);
  later.close();

  restore("main-2026-02-01.db", dir);
  const back = new DatabaseSync(join(dir, "main.db"));
  assert.equal(back.prepare("SELECT display_name AS n FROM users WHERE id = ?").get(who.id)!.n, "backed");
  assert.deepEqual(back.prepare("SELECT token_hash AS t FROM sessions WHERE user_id = ? ORDER BY t").all(who.id).map((row) => row.t), ["new", "old"]);
  back.close();
  // And the way back
  restore("before-restore.db", dir);
  const again = new DatabaseSync(join(dir, "main.db"));
  assert.equal(again.prepare("SELECT display_name AS n FROM users WHERE id = ?").get(who.id)!.n, "Changed");
  again.close();
});

test("a broken database is replaced, a broken copy is refused", async () => {
  const dir = mkdtempSync(join(tmpdir(), "marelle-restore-"));
  mkdirSync(join(dir, "backups"));
  backupDaily(join(dir, "backups"), "2026-02-01");
  writeFileSync(join(dir, "backups", "main-2026-02-02.db"), "not a database");
  writeFileSync(join(dir, "main.db"), "broken");
  assert.throws(() => restore("main-2026-02-02.db", dir), /restore\/damaged/);
  assert.throws(() => restore("../main.db", dir), /restore\/unknown/);
  assert.throws(() => restore("main-2026-03-02.db", dir), /restore\/unknown/);
  restore("main-2026-02-01.db", dir);
  const back = new DatabaseSync(join(dir, "main.db"));
  assert.ok(back.prepare("SELECT COUNT(*) AS n FROM users").get());
  back.close();
});

test("the files a copy needs outlive the cleanup", async () => {
  const who = await account("pictured");
  const folder = join(config.dataDir, "files", "images", who.id);
  mkdirSync(folder, { recursive: true });
  const old = new Date(Date.now() - 3 * 24 * 60 * 60 * 1000);
  for (const name of ["kept.png", "gone.png"]) {
    writeFileSync(join(folder, name), "x");
    utimesSync(join(folder, name), old, old);
  }
  db.run("UPDATE users SET profile_image = ? WHERE id = ?", `file:images/${who.id}/kept.png`, who.id);
  backupDaily(BACKUPS, "2026-02-03");
  db.run("UPDATE users SET profile_image = NULL WHERE id = ?", who.id);
  await cleanUp();
  assert.equal(existsSync(join(folder, "kept.png")), true);
  assert.equal(existsSync(join(folder, "gone.png")), false);
});
