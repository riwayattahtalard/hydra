// Sends everything this server holds to an empty one (`src/routes/move.ts`).
// The catalogue stays: the other server downloads its own. Nothing is
// deleted here, and until the last step nothing shows there.

import { createHash } from "node:crypto";
import { createReadStream, openAsBlob, readFileSync, rmSync } from "node:fs";
import { readdir, stat } from "node:fs/promises";
import { join } from "node:path";
import { pipeline } from "node:stream/promises";
import { config } from "./config.ts";
import { db } from "./db.ts";
import { FILE_KINDS } from "./files.ts";
import { sleep } from "./util.ts";

/** The other server's answer when it refuses, or why it couldn't be reached. */
export class MoveError extends Error {}

export async function moveTo(address: string, code: string, progress: (done: number, total: number) => void = () => {}) {
  const base = address.replace(/\/+$/, "");
  let token = "";
  const send = async (method: string, path: string, body: string | Blob): Promise<any> => {
    for (let tries = 1; ; tries++) {
      const response = await fetch(base + path, {
        method,
        body,
        headers: { "X-Move-Token": token, "Content-Type": typeof body === "string" ? "application/json" : "application/octet-stream" },
      }).catch(() => null);
      if (response?.ok) return response.json();
      const answer = (await response?.json().catch(() => null)) as { code?: string } | null | undefined;
      // Many small files go faster than one address may ask
      const busy = !response || response.status === 429 || response.status >= 500;
      if (!busy || path === "/move/start" || tries === 8) throw new MoveError(answer?.code ?? (response ? "move/refused" : "move/unreachable"));
      await sleep(tries * 1000);
    }
  };
  const sendFile = async (path: string, query: Record<string, string>, file: string) => {
    const digest = createHash("sha256");
    await pipeline(createReadStream(file), digest);
    const { size } = await stat(file);
    await send("PUT", `${path}?${new URLSearchParams({ ...query, size: String(size), hash: digest.digest("hex") })}`, await openAsBlob(file));
  };

  ({ token } = await send("POST", "/move/start", JSON.stringify({ code })));

  const root = join(config.dataDir, "files");
  const keys: string[] = [];
  for (const kind of FILE_KINDS) {
    for (const user of await readdir(join(root, kind)).catch(() => [] as string[])) {
      for (const name of await readdir(join(root, kind, user))) if (!name.endsWith(".part")) keys.push(`${kind}/${user}/${name}`);
    }
  }
  for (const [index, key] of keys.entries()) {
    progress(index, keys.length + 1);
    await sendFile("/move/file", { key }, join(root, key));
  }

  progress(keys.length, keys.length + 1);
  const copy = join(config.dataDir, "moving-out.db");
  rmSync(copy, { force: true });
  db.run("VACUUM INTO ?", copy);
  try {
    await sendFile("/move/database", {}, copy);
  } finally {
    rmSync(copy, { force: true });
  }
  await send("POST", "/move/finish", JSON.stringify({ secret: readFileSync(join(config.dataDir, "secret"), "utf8").trim() }));
  return keys.length;
}
