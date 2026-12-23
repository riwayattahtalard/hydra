// Upkeep, on the machine that runs the server: `npm run cli -- help`.

import { randomBytes } from "node:crypto";
import { existsSync, readdirSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { setPassword, signUp } from "./auth.ts";
import { catalogue, db } from "./db.ts";
import { usedBytes } from "./files.ts";
import { MoveError, moveTo } from "./move.ts";

const HELP = `Commands:
  users                          the accounts, and the room each one uses
  create-user <name> [email]     a new account, with a password it prints
  reset-password <name>          a new password it prints; signs its devices out
  admin <name> [off]             may (or may no longer) answer support, at /inbox
  delete-user <name>             an account and everything it holds
  saves <name>                   its cloud saves, and the older versions kept
  restore-save <id> <version>    puts an older version back as the newest one
  backup <file>                  a copy of main.db, safe while the server runs
  backup-daily <folder>          the same, one a day, the last 7 kept
  move <address> <code>          everything here to an empty server, with its invitation code
  resync                         downloads the whole catalogue again within 10 minutes`;

const [command, ...args] = process.argv.slice(2);
const fail = (message: string): never => {
  console.error(message);
  process.exit(1);
};
const user = (name: string | undefined) =>
  db.get("SELECT * FROM users WHERE username = ? OR id = ? OR email = ?", name ?? "", name ?? "", name ?? "") ?? fail(`No account named "${name ?? ""}"`);
const newPassword = () => randomBytes(9).toString("base64url");

switch (command) {
  case "users":
    for (const row of db.all("SELECT * FROM users ORDER BY created_at")) {
      const games = db.get("SELECT COUNT(*) AS n FROM library WHERE user_id = ?", row.id)!.n;
      console.log(`${row.id}  ${row.username}  ${row.email ?? "-"}  ${games} games  ${((await usedBytes(row.id)) / 1024 / 1024).toFixed(1)} MB`);
    }
    break;
  case "create-user": {
    const password = newPassword();
    await signUp({ username: args[0] ?? fail(HELP), email: args[1], password }).catch((error) => fail(`Refused: ${error.message}`));
    console.log(`Account ${args[0]} created. Password: ${password}`);
    break;
  }
  case "reset-password": {
    const password = newPassword();
    await setPassword(user(args[0]).id, password);
    console.log(`New password: ${password}`);
    break;
  }
  case "admin": {
    const { id, username } = user(args[0]);
    if (args[1] === "off") db.run("DELETE FROM admins WHERE user_id = ?", id);
    else db.run("INSERT OR IGNORE INTO admins VALUES (?)", id);
    console.log(args[1] === "off" ? `${username} no longer answers support` : `${username} answers support, at /inbox`);
    break;
  }
  case "delete-user":
    db.run("DELETE FROM users WHERE id = ?", user(args[0]).id);
    console.log("Deleted. Its files go at the next daily cleanup.");
    break;
  case "saves":
    for (const row of db.all("SELECT * FROM snapshots WHERE user_id = ? ORDER BY updated_at DESC", user(args[0]).id)) {
      const older = db.all("SELECT version, updated_at FROM snapshot_history WHERE snapshot_id = ? ORDER BY version DESC", row.id);
      console.log(`${row.id}  ${row.game_key}  version ${row.version} of ${row.updated_at}  ${row.file_count} files`);
      for (const old of older) console.log(`    older version ${old.version} of ${old.updated_at}`);
    }
    break;
  case "restore-save": {
    const row = db.get("SELECT * FROM snapshots WHERE id = ?", args[0] ?? "") ?? fail("No save with this id");
    const old = db.get("SELECT * FROM snapshot_history WHERE snapshot_id = ? AND version = ?", row.id, Number(args[1])) ?? fail("This version isn't kept");
    const files = JSON.parse(old.manifest).files as { sizeBytes: number }[];
    db.tx(() => {
      db.run("INSERT OR REPLACE INTO snapshot_history VALUES (?, ?, ?, ?, ?)", row.id, row.version, row.manifest, row.aggregate_hash, row.updated_at);
      db.run(
        "UPDATE snapshots SET version = version + 1, manifest = ?, aggregate_hash = ?, file_count = ?, total_size = ?, updated_at = ? WHERE id = ?",
        old.manifest, old.aggregate_hash, files.length, files.reduce((sum, file) => sum + file.sizeBytes, 0), new Date().toISOString(), row.id,
      );
    });
    console.log(`Version ${args[1]} is back, as version ${row.version + 1}. The app offers it at the next sync.`);
    break;
  }
  case "backup": {
    const file = args[0] ?? fail(HELP);
    if (existsSync(file)) fail(`${file} already exists`);
    db.run("VACUUM INTO ?", file);
    console.log(`Saved to ${file}`);
    break;
  }
  case "backup-daily": {
    const folder = args[0] ?? fail(HELP);
    const file = join(folder, `main-${new Date().toISOString().slice(0, 10)}.db`);
    if (!existsSync(file)) {
      rmSync(`${file}.part`, { force: true });
      db.run("VACUUM INTO ?", `${file}.part`);
      renameSync(`${file}.part`, file);
    }
    const copies = readdirSync(folder).filter((name) => /^main-\d{4}-\d\d-\d\d\.db$/.test(name)).sort();
    for (const name of copies.slice(0, -7)) rmSync(join(folder, name));
    console.log(`Saved to ${file}`);
    break;
  }
  case "move": {
    const code = args[1] ?? process.env.MOVE_CODE ?? fail(HELP);
    let shown = 0;
    const files = await moveTo(args[0] ?? fail(HELP), code, (done, total) => {
      if (Date.now() - shown > 1000) console.log(`progress ${done}/${total}`);
      shown = Date.now();
    }).catch((error) => fail(error instanceof MoveError ? error.message : `move/failed ${error}`));
    console.log(`Moved, with ${files} files. This server's data is still here: don't run both.`);
    break;
  }
  case "resync":
    catalogue.run("DELETE FROM cache WHERE key LIKE 'job%'");
    console.log("The catalogue downloads again within 10 minutes.");
    break;
  default:
    console.log(HELP);
}
