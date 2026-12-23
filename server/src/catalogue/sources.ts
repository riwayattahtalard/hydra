// Download sources: JSON lists whose address a user adds in the settings. The
// server ships with none. Each entry is tied to the catalogue game its title
// names.

import { catalogue as db } from "../db.ts";
import { ApiError } from "../http.ts";
import { logError, normalizeTitle, nowIso, parseJson, sha256, shortId } from "../util.ts";
import { fetchPublic } from "./fetch-public.ts";

const MAX_BYTES = 64 * 1024 * 1024;
const MAX_ENTRIES = 100_000;
export const REFRESH_MS = 6 * 60 * 60 * 1000;

/** The catalogue game a listed title names: the longest run of its first words that is a game's name. */
export function matchTitle(title: string, find: (norm: string) => number | undefined): number | undefined {
  const plain = title
    .replace(/[([{].*?[)\]}]/g, " ")
    .replace(/\bv(?:ersion)?\s?\d[\w.]*.*$/i, " ")
    .replace(/\s[+|].*$/, " ");
  const words = normalizeTitle(plain).split(" ").filter(Boolean).slice(0, 16);
  for (let length = words.length; length > 0; length--) {
    // "Portal" is not what "Portal 2" names
    if (length < words.length && /^(\d+|[ivx]+)$/.test(words[length]!)) continue;
    // One leftover word of a long title says too little
    if (length === 1 && words.length > 3) break;
    const id = find(words.slice(0, length).join(" "));
    if (id !== undefined) return id;
  }
  return undefined;
}

const findSteam = (norm: string) =>
  db.get<{ id: number }>("SELECT id FROM games WHERE norm = ? AND shop = 'steam' ORDER BY popularity DESC LIMIT 1", norm)?.id;

interface Entry { title: string; uris: string[]; uriGroups?: string[][]; uploadDate?: string; fileSize?: string }

export function readSource(bytes: Buffer): { name: string; downloads: Entry[] } {
  const data = parseJson<any>(bytes.toString("utf8").replace(/^\uFEFF/, ""), null);
  if (!data || typeof data.name !== "string" || !Array.isArray(data.downloads)) throw new Error("not a download source");
  const strings = (value: unknown) => (Array.isArray(value) ? value.filter((v): v is string => typeof v === "string" && v.length > 0) : []);
  const downloads = data.downloads.slice(0, MAX_ENTRIES).flatMap((entry: any) => {
    const uris = strings(entry?.uris);
    const uriGroups = Array.isArray(entry?.uriGroups) ? entry.uriGroups.map(strings) : undefined;
    if (typeof entry?.title !== "string" || (uris.length === 0 && !uriGroups?.length)) return [];
    const text = (value: unknown) => (typeof value === "string" ? value : undefined);
    return [{ title: entry.title.trim(), uris, uriGroups, uploadDate: text(entry.uploadDate), fileSize: text(entry.fileSize) }];
  });
  return { name: data.name.trim().slice(0, 100) || "Source", downloads };
}

export function saveSource(id: string, data: ReturnType<typeof readSource>, hash: string) {
  db.tx(() => {
    // An entry keeps its id and date while its title and links stay the same
    const before = new Map(db.all("SELECT id, created_at FROM repacks WHERE source_id = ?", id).map((row) => [row.id as string, row.created_at as string]));
    db.run("DELETE FROM repacks WHERE source_id = ?", id);
    const now = nowIso();
    let count = 0;
    for (const entry of data.downloads) {
      const key = sha256(JSON.stringify([id, entry.title, entry.uris, entry.uriGroups ?? null])).slice(0, 24);
      const game = matchTitle(entry.title, findSteam);
      const { changes } = db.run(
        "INSERT OR IGNORE INTO repacks VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        key, id, entry.title, JSON.stringify(entry.uris), entry.uriGroups ? JSON.stringify(entry.uriGroups) : null,
        entry.fileSize ?? null, entry.uploadDate ?? null, before.get(key) ?? now, game ?? null,
      );
      count += Number(changes);
    }
    db.run("UPDATE sources SET name = ?, status = 'MATCHED', download_count = ?, content_hash = ?, checked_at = ? WHERE id = ?", data.name, count, hash, Date.now(), id);
  });
}

async function refresh(id: string) {
  const source = db.get("SELECT * FROM sources WHERE id = ?", id);
  if (!source) return;
  try {
    const bytes = await fetchPublic(source.url, MAX_BYTES);
    const hash = sha256(bytes);
    if (hash === source.content_hash) db.run("UPDATE sources SET checked_at = ?, status = 'MATCHED' WHERE id = ?", Date.now(), id);
    else saveSource(id, readSource(bytes), hash);
  } catch (error) {
    logError(`Source ${id}`, error);
    // What it listed before stays usable
    db.run("UPDATE sources SET checked_at = ?, status = CASE WHEN content_hash IS NULL THEN 'FAILED' ELSE status END WHERE id = ?", Date.now(), id);
  }
}

export async function addSource(url: string) {
  let address: string;
  try {
    address = new URL(url).href;
  } catch {
    throw new ApiError(400, "download-source/bad-url");
  }
  const known = db.get("SELECT * FROM sources WHERE url = ?", address);
  if (known && known.status !== "FAILED") return describe(known);
  let bytes: Buffer;
  let data: ReturnType<typeof readSource>;
  try {
    bytes = await fetchPublic(address, MAX_BYTES);
    data = readSource(bytes);
  } catch (error) {
    logError("New source refused", error);
    throw new ApiError(400, "download-source/unreadable");
  }
  const id = known?.id ?? db.get("SELECT id FROM sources WHERE url = ?", address)?.id ?? shortId();
  db.run("INSERT OR IGNORE INTO sources (id, url, name, fingerprint, status, created_at) VALUES (?, ?, ?, ?, 'MATCHING', ?)", id, address, data.name, sha256(address).slice(0, 32), nowIso());
  saveSource(id, data, sha256(bytes));
  return describe(db.get("SELECT * FROM sources WHERE id = ?", id)!);
}

export const describe = (source: Record<string, any>) => ({
  id: source.id, name: source.name, url: source.url, status: source.status, downloadCount: source.download_count,
  fingerprint: source.fingerprint, createdAt: source.created_at,
});

let refreshing = false;
export async function refreshSources() {
  if (refreshing) return;
  refreshing = true;
  try {
    for (const { id } of db.all("SELECT id FROM sources WHERE checked_at < ?", Date.now() - REFRESH_MS)) await refresh(id);
  } finally {
    refreshing = false;
  }
}

/** After a catalogue sync: tie the entries that had no game yet. */
export function rematch() {
  const rows = db.all("SELECT id, title FROM repacks WHERE game_id IS NULL");
  for (let i = 0; i < rows.length; i += 1000) {
    db.tx(() => {
      for (const row of rows.slice(i, i + 1000)) {
        const game = matchTitle(row.title, findSteam);
        if (game !== undefined) db.run("UPDATE repacks SET game_id = ? WHERE id = ?", game, row.id);
      }
    });
  }
}
