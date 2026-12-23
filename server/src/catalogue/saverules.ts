// Where each game keeps its saves: the open Ludusavi manifest, put in the
// shape the app reads, by Steam id. The app asks for one game at a time
// (`/games/steam/:id/save-rules`); the whole file is its way out.

import { once } from "node:events";
import { createWriteStream } from "node:fs";
import { rename } from "node:fs/promises";
import { join } from "node:path";
import { finished } from "node:stream/promises";
import { config } from "../config.ts";
import { catalogue as db } from "../db.ts";
import { sha256 } from "../util.ts";

const SOURCE = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
export const RULES_FILE = join(config.dataDir, "save-rules.yaml");

type Rule = { path: string; tags: string[]; when: { os?: string; store?: string }[] };
type Game = { files: Rule[]; installDirs: string[]; executables: string[] };

/** Where copies that run without Steam keep a game's saves. */
const COMMON = [
  "<winAppData>/Goldberg SteamEmu Saves", "<winPublic>/Documents/Steam/CODEX", "<winPublic>/Documents/Steam/RUNE", "<winAppData>/Steam/CODEX",
  "<winPublic>/Documents/OnlineFix", "<winPublic>/Documents/EMPRESS", "<winProgramData>/RLD!", "<winAppData>/GSE Saves",
];

function text(raw: string): string {
  if (raw.startsWith('"')) return JSON.parse(raw);
  if (raw.startsWith("'")) return raw.slice(1, -1).replaceAll("''", "'");
  return raw;
}

/** Reads the manifest line by line: it is written by a program, always with the same shape. */
export function readManifest(yaml: string): Map<string, Game> {
  const games = new Map<string, Game>();
  let game: Game = { files: [], installDirs: [], executables: [] };
  let id = "";
  let section = "";
  let list = "";
  const keep = () => {
    if (!id) return;
    const known = games.get(id);
    if (!known) return void games.set(id, game);
    known.files.push(...game.files.filter((rule) => !known.files.some((other) => other.path === rule.path)));
    known.installDirs.push(...game.installDirs);
    known.executables.push(...game.executables);
  };
  for (const line of yaml.split(/\r?\n/)) {
    const entry = line.trimStart();
    if (!entry || entry.startsWith("#") || entry === "---") continue;
    const depth = line.length - entry.length;
    const key = () => text(entry.replace(/:(?: \{\})?$/, ""));
    if (depth === 0) {
      keep();
      game = { files: [], installDirs: [], executables: [] };
      id = section = "";
    } else if (depth === 2) section = entry.replace(/:.*$/, "");
    else if (depth === 4) {
      list = "";
      if (section === "steam") id = /^id: (\d+)$/.exec(entry)?.[1] ?? id;
      else if (section === "files") game.files.push({ path: key(), tags: [], when: [] });
      else if (section === "installDir") game.installDirs.push(key());
      else if (section === "launch" && key().startsWith("<base>/")) game.executables.push(key().slice("<base>/".length).toLowerCase());
    } else if (section === "files") {
      const rule = game.files.at(-1)!;
      if (depth === 6) list = entry;
      else if (list === "tags:" && entry.startsWith("- ")) rule.tags.push(text(entry.slice(2)));
      else if (list === "when:") {
        if (entry.startsWith("- ")) rule.when.push({});
        const [, name, value] = /^(?:- )?(os|store): (.+)$/.exec(entry) ?? [];
        if (name) rule.when.at(-1)![name as "os" | "store"] = text(value!);
      }
    }
  }
  keep();
  return games;
}

export const filesOf = (id: string, game?: Game): Rule[] => [
  ...(game?.files ?? []).map((rule) => ({ ...rule, when: rule.when.filter((when) => when.os || when.store) })),
  ...COMMON.map((folder) => ({ path: `${folder}/${id}`, tags: [], when: [] })),
];

export async function syncSaveRules() {
  const response = await fetch(SOURCE, { signal: AbortSignal.timeout(180_000) });
  if (!response.ok) throw new Error(`the save rules answered ${response.status}`);
  const games = readManifest(await response.text());
  if (games.size < 10_000) throw new Error("the save rules are too short");

  const out = createWriteStream(`${RULES_FILE}.part`);
  for (const [id, game] of games) {
    const files = filesOf(id, game).map(({ path, tags, when }) => `    ${JSON.stringify(path)}: ${JSON.stringify(tags.length || when.length ? { tags, when } : {})}\n`);
    if (!out.write(`"${id}":\n  files:\n${files.join("")}`)) await once(out, "drain");
  }
  await finished(out.end());
  await rename(`${RULES_FILE}.part`, RULES_FILE);

  db.tx(() => {
    db.run("DELETE FROM save_rules");
    for (const [id, game] of games) db.run("INSERT INTO save_rules VALUES (?, ?)", id, JSON.stringify(game));
  });
  return games.size;
}

/** The app's document for one game, or null while the rules aren't there yet. */
export function saveRules(appId: string) {
  const row = db.get("SELECT rules FROM save_rules WHERE app_id = ?", appId);
  if (!row && !db.get("SELECT 1 AS ok FROM save_rules LIMIT 1")) return null;
  const game: Game | undefined = row && JSON.parse(row.rules as string);
  const document = { formatVersion: 1, shop: "steam", objectId: appId, installDirs: game?.installDirs ?? [], executables: game?.executables ?? [], files: filesOf(appId, game) };
  return { ...document, revision: sha256(JSON.stringify(document)).slice(0, 32) };
}
