// The executables of each game, from the list Discord publishes to detect
// what people play.

import { catalogue as db } from "../db.ts";
import { getJson } from "./steam.ts";

export async function syncExecutables() {
  const apps: any[] = await getJson("https://discord.com/api/v9/applications/detectable", 180_000);
  if (!Array.isArray(apps) || apps.length < 1000) throw new Error("the list is too short");
  db.tx(() => {
    db.run("DELETE FROM executables");
    for (const app of apps) {
      const ids = (app.third_party_skus ?? []).filter((sku: any) => sku.distributor === "steam").map((sku: any) => String(sku.id ?? sku.sku ?? ""));
      for (const executable of app.executables ?? []) {
        if (executable.is_launcher || !["win32", "linux"].includes(executable.os) || !executable.name) continue;
        for (const id of ids) {
          if (/^\d+$/.test(id)) db.run("INSERT OR IGNORE INTO executables VALUES (?, ?, ?)", id, executable.os, String(executable.name).toLowerCase());
        }
      }
    }
  });
  return apps.length;
}

/** The app's `{ windows, linux }`; `folder` marks a name other games use too. */
export function executablesOf(appId: string) {
  const out: { windows: object[]; linux: object[] } = { windows: [], linux: [] };
  const rows = db.all(
    `SELECT e.os, e.name, EXISTS (SELECT 1 FROM executables o WHERE o.os = e.os AND o.name = e.name AND o.app_id <> e.app_id) AS shared
     FROM executables e WHERE e.app_id = ?`,
    appId,
  );
  for (const row of rows) out[row.os === "win32" ? "windows" : "linux"].push(row.shared ? { exe: row.name, folder: null } : { exe: row.name });
  return out;
}
