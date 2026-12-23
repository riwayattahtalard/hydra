// Takes in everything another Marelle server holds (`src/move.ts` sends it):
// the one a PC ran until the Raspberry Pi came. Only while nobody has an
// account here, and only with the invitation code.

import { rmSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { adoptSecret, safeEqual, signature } from "../auth.ts";
import { config } from "../config.ts";
import { db, type Row } from "../db.ts";
import { pathOf, receive } from "../files.ts";
import { ApiError, rateLimit, route, str, type Ctx } from "../http.ts";
import { log } from "../util.ts";

const TOKEN_MS = 12 * 60 * 60 * 1000;
const incoming = join(config.dataDir, "moving.db");

export const isEmpty = () => !db.get("SELECT 1 FROM users LIMIT 1");

function check(ctx: Ctx) {
  const [expires = "", sign = ""] = String(ctx.req.headers["x-move-token"] ?? "").split(".");
  if (!safeEqual(sign, signature("move", expires)) || !(Number(expires) > Date.now())) throw new ApiError(403, "move/not-started");
  if (!isEmpty()) throw new ApiError(409, "move/not-empty");
}
const sizeAndHash = (ctx: Ctx): [number, string] => {
  const [size, hash] = [Number(ctx.query.get("size")), ctx.query.get("hash") ?? ""];
  if (!Number.isSafeInteger(size) || size < 0 || !/^[a-f0-9]{64}$/.test(hash)) throw new ApiError(400, "move/bad-file");
  return [size, hash];
};

route("POST", "/move/start", async (ctx) => {
  rateLimit(`move:${ctx.ip}`, 10, 30 * 60_000);
  const { code } = await ctx.json();
  if (!config.inviteCode || !safeEqual(str(code, "move/bad-code", 200), config.inviteCode)) throw new ApiError(403, "move/bad-code");
  if (!isEmpty()) throw new ApiError(409, "move/not-empty");
  const expires = String(Date.now() + TOKEN_MS);
  return { token: `${expires}.${signature("move", expires)}` };
});
route("PUT", "/move/file", async (ctx) => {
  check(ctx);
  await receive(ctx, pathOf(ctx.query.get("key") ?? ""), ...sizeAndHash(ctx));
  return { ok: true };
});
route("PUT", "/move/database", async (ctx) => {
  check(ctx);
  await receive(ctx, incoming, ...sizeAndHash(ctx));
  return { ok: true };
});

const quoted = (name: string) => `"${name.replaceAll('"', '""')}"`;

/** Every table of the other server in place of the empty ones here. */
function copyTables() {
  const other = new DatabaseSync(incoming, { readOnly: true });
  const tables = new Map<string, string[]>();
  try {
    if ((other.prepare("PRAGMA quick_check").get() as Row).quick_check !== "ok") throw new ApiError(400, "move/damaged");
    for (const { name } of other.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").all() as Row[]) {
      const columns = (other.prepare(`PRAGMA table_info(${quoted(name)})`).all() as Row[]).map((column) => String(column.name));
      const here = new Set(db.all(`PRAGMA table_info(${quoted(name)})`).map((column) => column.name));
      // A newer server wrote it: something would be lost
      if (columns.some((column) => !here.has(column))) throw new ApiError(409, "move/older-server");
      tables.set(name, columns);
    }
    if (!tables.has("users") || !tables.has("meta")) throw new ApiError(400, "move/damaged");
  } finally {
    other.close();
  }
  db.raw.prepare("ATTACH ? AS moved").run(incoming);
  try {
    db.tx(() => {
      if (!isEmpty()) throw new ApiError(409, "move/not-empty");
      // The tables point at one another: checked at the end, not row by row
      db.raw.exec("PRAGMA defer_foreign_keys = ON");
      for (const table of tables.keys()) db.raw.exec(`DELETE FROM main.${quoted(table)}`);
      for (const [table, columns] of tables) {
        const list = columns.map(quoted).join(", ");
        db.raw.exec(`INSERT INTO main.${quoted(table)} (${list}) SELECT ${list} FROM moved.${quoted(table)}`);
      }
    });
  } finally {
    db.raw.exec("DETACH moved");
  }
}

route("POST", "/move/finish", async (ctx) => {
  check(ctx);
  const { secret } = await ctx.json();
  if (!/^[a-f0-9]{64,}$/.test(String(secret))) throw new ApiError(400, "move/bad-secret");
  copyTables();
  // The sessions and the sealed keys of the other server stay good
  adoptSecret(secret);
  for (const end of ["", "-wal", "-shm"]) rmSync(incoming + end, { force: true });
  log("Everything from another Marelle server was moved here");
  return { ok: true, users: db.get("SELECT COUNT(*) AS n FROM users")!.n };
});
