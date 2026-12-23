// Libraries brought in from a linked account (Steam, Epic). The app reads the
// account itself and sends what it found; here it joins the library, apart
// from what was played with Marelle, so unlinking takes away only that.

import { giveBadges } from "./badges.ts";
import { db, type Row } from "./db.ts";
import { ApiError } from "./http.ts";
import { longId, nowIso, parseJson } from "./util.ts";

export type Provider = "steam" | "epic";
export interface ImportedGame {
  objectId: string;
  title: string | null;
  seconds: number;
  lastPlayed: string | null;
  details?: Row;
  /** Absent when they couldn't be read: what was known stays. */
  unlocks?: { name: string; at: number }[];
}
const MAX_SECONDS = 100 * 365 * 24 * 3600;
export const secondsOf = (value: unknown) => {
  const number = Number(value);
  return Number.isFinite(number) ? Math.min(MAX_SECONDS, Math.max(0, Math.trunc(number))) : 0;
};
export function pastDate(value: unknown): string | null {
  const time = typeof value === "string" ? Date.parse(value) : NaN;
  return time > 0 ? new Date(Math.min(time, Date.now())).toISOString() : null;
}

/** What the library row shows of its imports. */
function refreshRow(userId: string, shop: string, objectId: string) {
  const sum = db.get("SELECT COALESCE(SUM(play_time), 0) AS time, MAX(last_played) AS last FROM imports WHERE user_id = ? AND provider = ? AND object_id = ?", userId, shop, objectId)!;
  db.run("UPDATE library SET import_time = ?, import_last = ? WHERE user_id = ? AND shop = ? AND object_id = ?", sum.time, sum.last, userId, shop, objectId);
}
function put(userId: string, provider: Provider, game: ImportedGame) {
  db.run(
    "INSERT OR IGNORE INTO library (id, user_id, shop, object_id, title, source, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    longId(), userId, provider, game.objectId, game.title, provider, nowIso(),
  );
  if (game.title) db.run("UPDATE library SET title = COALESCE(title, ?) WHERE user_id = ? AND shop = ? AND object_id = ?", game.title, userId, provider, game.objectId);
  db.run(
    `INSERT INTO imports VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET play_time = excluded.play_time,
       last_played = COALESCE(excluded.last_played, last_played), details = excluded.details`,
    userId, provider, game.objectId, game.seconds, game.lastPlayed, JSON.stringify(game.details ?? {}),
  );
  for (const unlock of game.unlocks ?? []) {
    db.run(
      `INSERT INTO unlocks (user_id, shop, object_id, name, unlock_time, origin) VALUES (?, ?, ?, ?, ?, ?)
       ON CONFLICT DO UPDATE SET unlock_time = MIN(unlock_time, excluded.unlock_time)`,
      userId, provider, game.objectId, unlock.name, unlock.at, provider,
    );
  }
  refreshRow(userId, provider, game.objectId);
}
function drop(userId: string, provider: Provider, objectId: string) {
  db.run("DELETE FROM imports WHERE user_id = ? AND provider = ? AND object_id = ?", userId, provider, objectId);
  db.run("DELETE FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ? AND origin = ?", userId, provider, objectId, provider);
  // A game that only came with the account leaves with it
  const gone = db.run("DELETE FROM library WHERE user_id = ? AND shop = ? AND object_id = ? AND source = ? AND play_time = 0", userId, provider, objectId, provider);
  // The app may have sent the same achievements back as its own
  if (gone.changes) db.run("DELETE FROM unlocks WHERE user_id = ? AND shop = ? AND object_id = ?", userId, provider, objectId);
  refreshRow(userId, provider, objectId);
}
/** Adds or updates games. `complete`: the list is the whole account, so the others are gone from it. */
export function importGames(userId: string, provider: Provider, games: ImportedGame[], complete: boolean) {
  db.tx(() => {
    const seen = new Set<string>();
    for (const game of games) {
      put(userId, provider, game);
      seen.add(game.objectId);
    }
    if (!complete) return;
    for (const row of db.all("SELECT object_id FROM imports WHERE user_id = ? AND provider = ?", userId, provider)) {
      if (!seen.has(row.object_id)) drop(userId, provider, row.object_id);
    }
  });
  giveBadges(userId);
}
export function forgetImports(userId: string, provider: Provider) {
  db.tx(() => {
    for (const row of db.all("SELECT object_id FROM imports WHERE user_id = ? AND provider = ?", userId, provider)) drop(userId, provider, row.object_id);
    // Those of games taken out of the library meanwhile too
    db.run("DELETE FROM unlocks WHERE user_id = ? AND origin = ?", userId, provider);
    db.run("DELETE FROM sync_runs WHERE user_id = ? AND provider = ?", userId, provider);
  });
}

// ---- linked accounts

export const linkOf = (userId: string, provider: string) => db.get("SELECT * FROM links WHERE user_id = ? AND provider = ?", userId, provider);
export const isLinked = (userId: string, provider: string) => linkOf(userId, provider)?.active === 1;
export function link(userId: string, provider: string, account: { id: string; name: string; picture?: string | null; secret?: string | null }) {
  const other = db.get("SELECT 1 FROM links WHERE provider = ? AND account_id = ? AND user_id <> ? AND active = 1", provider, account.id, userId);
  if (other) throw new ApiError(409, `profile/${provider}-already-linked`);
  db.run(
    `INSERT INTO links (user_id, provider, id, account_id, name, picture, secret, active, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, 1, ?)
     ON CONFLICT DO UPDATE SET id = CASE WHEN account_id = excluded.account_id AND active THEN id ELSE excluded.id END, account_id = excluded.account_id, name = excluded.name,
       picture = excluded.picture, secret = excluded.secret, active = 1, status = 'active'`,
    userId, provider, longId(), account.id, account.name, account.picture ?? null, account.secret ?? null, nowIso(),
  );
  return linkOf(userId, provider)!;
}
export const unlink = (userId: string, provider: string) => db.run("DELETE FROM links WHERE user_id = ? AND provider = ?", userId, provider);

// ---- a sync: started, sent in parts, then taken in at once

export const latestRun = (userId: string, provider: Provider) =>
  db.get("SELECT * FROM sync_runs WHERE user_id = ? AND provider = ? ORDER BY created_at DESC, rowid DESC LIMIT 1", userId, provider);
/** A new run takes the place of one left behind (the app was closed, another computer started one). */
export function startRun(userId: string, provider: Provider, trigger: string): string {
  const id = longId();
  db.tx(() => {
    db.run("DELETE FROM sync_runs WHERE user_id = ? AND provider = ? AND status = 'PENDING'", userId, provider);
    db.run("INSERT INTO sync_runs (id, user_id, provider, trigger_name, created_at) VALUES (?, ?, ?, ?, ?)", id, userId, provider, trigger, nowIso());
    db.run("DELETE FROM sync_runs WHERE user_id = ? AND provider = ? AND id NOT IN (SELECT id FROM sync_runs WHERE user_id = ? AND provider = ? ORDER BY created_at DESC, rowid DESC LIMIT 5)", userId, provider, userId, provider);
  });
  return id;
}
/** 409, not 404: a 404 makes the app try an older way of sending. */
export function pendingRun(userId: string, provider: Provider, id: string): Row {
  const row = db.get("SELECT * FROM sync_runs WHERE id = ? AND user_id = ? AND provider = ? AND status = 'PENDING'", id, userId, provider);
  if (!row) throw new ApiError(409, "profile/sync-run-not-pending");
  return row;
}
export function keepPart(run: Row, index: unknown, body: Row) {
  const [part, total] = [Number(index), Number(body.totalChunks)];
  if (!Number.isInteger(total) || total < 1 || total > 1000 || !Number.isInteger(part) || part < 0 || part >= total || !Array.isArray(body.games)) {
    throw new ApiError(400, "profile/bad-snapshot");
  }
  db.run("UPDATE sync_runs SET parts = ? WHERE id = ?", total, run.id);
  db.run("INSERT OR REPLACE INTO sync_parts VALUES (?, ?, ?)", run.id, part, JSON.stringify(body.games));
}
export function finishRun(userId: string, provider: Provider, run: Row, read: (rows: Row[]) => ImportedGame[]) {
  const parts = db.all("SELECT games FROM sync_parts WHERE run_id = ? ORDER BY part", run.id);
  if (parts.length === 0 || parts.length !== run.parts) throw new ApiError(409, "profile/snapshot-incomplete");
  const games = read(parts.flatMap((part) => parseJson<Row[]>(part.games, [])));
  importGames(userId, provider, games, true);
  const now = nowIso();
  db.tx(() => {
    db.run("DELETE FROM sync_parts WHERE run_id = ?", run.id);
    db.run("UPDATE sync_runs SET status = 'SUCCEEDED', games_count = ?, completed_at = ? WHERE id = ?", games.length, now, run.id);
    db.run("UPDATE links SET synced_at = ? WHERE user_id = ? AND provider = ?", now, userId, provider);
  });
}
export const cancelRun = (userId: string, provider: Provider, id: string) =>
  db.run("DELETE FROM sync_runs WHERE id = ? AND user_id = ? AND provider = ? AND status = 'PENDING'", id, userId, provider);
