// Cloud saves: a snapshot per game, made of files kept once each by content.
// The app checks these answers key by key: don't add fields.

import { stat } from "node:fs/promises";
import { requireUser } from "../auth.ts";
import { db, type Row } from "../db.ts";
import { assertRoom, downloadUrl, pathOf, uploadUrl } from "../files.ts";
import { ApiError, route, str, type Ctx } from "../http.ts";
import { longId, nowIso, parseJson } from "../util.ts";

const HASH = /^[a-f0-9]{64}$/;
const PENDING_MS = 6 * 60 * 60 * 1000;
/** The versions kept beside the current one, for `cli.ts saves restore`. */
const HISTORY = 3;

interface SaveFile { variantId: string; rawPath: string; relativePath: string; hash: string; sizeBytes: number; lastModifiedAt: string; stateMetadata?: unknown }
interface Manifest { shop: string; objectId: string; recompilationSlug?: string; customPathRawPaths: unknown[]; variants: unknown[]; files: SaveFile[] }

function gameKey(shop: unknown, objectId: unknown, slug: unknown) {
  if (typeof slug === "string" && slug) return `recompilation:${slug.slice(0, 100)}`;
  return `${str(shop, "game/bad-shop", 30)}:${str(objectId, "game/bad-object-id", 200)}`;
}
const queryKey = (ctx: Ctx) => gameKey(ctx.query.get("shop"), ctx.query.get("objectId"), ctx.query.get("recompilationSlug"));
const blobKey = (userId: string, hash: string) => `saves/${userId}/${hash}`;
const hasBlob = async (userId: string, file: SaveFile) =>
  (await stat(pathOf(blobKey(userId, file.hash))).catch(() => null))?.size === file.sizeBytes;

function readFiles(value: unknown): SaveFile[] {
  if (!Array.isArray(value) || value.length > 50_000) throw new ApiError(400, "game/cloud-save-bad-files");
  const seen = new Set<string>();
  return value.map((file) => {
    const ok =
      typeof file?.variantId === "string" && typeof file.rawPath === "string" && typeof file.relativePath === "string" &&
      HASH.test(file.hash) && Number.isSafeInteger(file.sizeBytes) && file.sizeBytes >= 0 && typeof file.lastModifiedAt === "string";
    const key = JSON.stringify([file?.variantId, file?.rawPath, file?.relativePath]);
    if (!ok || seen.has(key)) throw new ApiError(400, "game/cloud-save-bad-files");
    seen.add(key);
    const { variantId, rawPath, relativePath, hash, sizeBytes, lastModifiedAt, stateMetadata } = file;
    return { variantId, rawPath, relativePath, hash, sizeBytes, lastModifiedAt, ...(stateMetadata === undefined ? {} : { stateMetadata }) };
  });
}

const SNAPSHOTS = "/profile/cloud-saves/snapshots";
route("GET", SNAPSHOTS, (ctx) =>
  db.all("SELECT * FROM snapshots WHERE user_id = ? AND game_key = ?", requireUser(ctx), queryKey(ctx)).map((row) => ({
    id: row.id, version: row.version, createdAt: row.created_at, updatedAt: row.updated_at, fileCount: row.file_count,
    totalSizeBytes: row.total_size, aggregateHash: row.aggregate_hash,
  })));
route("DELETE", SNAPSHOTS, (ctx) => {
  db.run("DELETE FROM snapshots WHERE user_id = ? AND game_key = ?", requireUser(ctx), queryKey(ctx));
  return {};
});

function requireSnapshot(ctx: Ctx) {
  const row = db.get("SELECT * FROM snapshots WHERE id = ? AND user_id = ?", ctx.query.get("snapshotId"), requireUser(ctx));
  if (!row) throw new ApiError(404, "game/cloud-save-snapshot-not-found");
  return { row, manifest: parseJson<Manifest>(row.manifest, null as never) };
}
route("GET", "/profile/cloud-saves/snapshot-restore-manifest", (ctx) => {
  const { row, manifest } = requireSnapshot(ctx);
  const { shop, objectId, recompilationSlug, customPathRawPaths, variants, files } = manifest;
  return {
    snapshot: { id: row.id, version: row.version, shop, objectId, ...(recompilationSlug ? { recompilationSlug } : {}) },
    customPathRawPaths, variants, files,
  };
});
route("GET", "/profile/cloud-saves/snapshot-download-urls", (ctx) => {
  const { row, manifest } = requireSnapshot(ctx);
  return manifest.files.map((file) => ({ ...file, downloadUrl: downloadUrl(ctx.base, blobKey(row.user_id, file.hash)) }));
});

const versionOf = (userId: string, key: string) => (db.get("SELECT version FROM snapshots WHERE user_id = ? AND game_key = ?", userId, key)?.version ?? 0) as number;

route("POST", "/profile/cloud-saves/prepare-snapshot", async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const key = gameKey(body.shop, body.objectId, body.recompilationSlug);
  if (!HASH.test(body.snapshotHash)) throw new ApiError(400, "game/cloud-save-bad-hash");
  const base = Number(body.baseVersion ?? 0);
  if (base !== versionOf(userId, key)) throw new ApiError(409, "game/cloud-save-version-conflict");
  const files = readFiles(body.files);
  const manifest: Manifest = {
    shop: body.shop, objectId: body.objectId, ...(body.recompilationSlug ? { recompilationSlug: body.recompilationSlug } : {}),
    customPathRawPaths: Array.isArray(body.customPathRawPaths) ? body.customPathRawPaths : [],
    variants: Array.isArray(body.variants) ? body.variants : [], files,
  };
  const wanted = new Map<string, SaveFile>();
  for (const file of files) if (!wanted.has(file.hash) && !(await hasBlob(userId, file))) wanted.set(file.hash, file);
  await assertRoom(userId, [...wanted.values()].reduce((sum, file) => sum + file.sizeBytes, 0));
  const id = longId();
  db.run("DELETE FROM pending_snapshots WHERE expires_at < ?", Date.now());
  db.run("INSERT INTO pending_snapshots VALUES (?, ?, ?, ?, ?, ?, NULL, ?)", id, userId, key, base, body.snapshotHash, JSON.stringify(manifest), Date.now() + PENDING_MS);
  return {
    pendingSnapshotId: id,
    snapshotHash: body.snapshotHash,
    files: files.map(({ variantId, rawPath, relativePath, hash, sizeBytes }) =>
      wanted.has(hash)
        ? {
            variantId, rawPath, relativePath, status: "upload", uploadUrl: uploadUrl(ctx.base, blobKey(userId, hash), sizeBytes, hash),
            requiredHeaders: { "Content-Length": String(sizeBytes), "x-amz-checksum-sha256": Buffer.from(hash, "hex").toString("base64") },
          }
        : { variantId, rawPath, relativePath, status: "skip" }),
  };
});

route("POST", "/profile/cloud-saves/commit-snapshot", async (ctx) => {
  const userId = requireUser(ctx);
  const pending = db.get("SELECT * FROM pending_snapshots WHERE id = ? AND user_id = ?", String((await ctx.json()).pendingSnapshotId ?? ""), userId);
  if (!pending) throw new ApiError(404, "game/cloud-save-pending-snapshot-not-found");
  if (pending.committed) return parseJson<Row>(pending.committed, {});
  if (pending.expires_at < Date.now()) throw new ApiError(410, "game/cloud-save-pending-snapshot-expired");
  const { files } = parseJson<Manifest>(pending.manifest, null as never);
  for (const file of files) if (!(await hasBlob(userId, file))) throw new ApiError(409, "game/cloud-save-pending-snapshot-incomplete");
  return db.tx(() => {
    const again = db.get("SELECT committed FROM pending_snapshots WHERE id = ?", pending.id)?.committed;
    if (again) return parseJson<Row>(again, {});
    const current = db.get("SELECT * FROM snapshots WHERE user_id = ? AND game_key = ?", userId, pending.game_key);
    if ((current?.version ?? 0) !== pending.base_version) throw new ApiError(409, "game/cloud-save-version-conflict");
    const now = nowIso();
    const result = {
      snapshotId: current?.id ?? longId(), version: pending.base_version + 1, fileCount: files.length,
      totalSizeBytes: files.reduce((sum, file) => sum + file.sizeBytes, 0), aggregateHash: pending.aggregate_hash,
    };
    if (current) {
      db.run("INSERT OR REPLACE INTO snapshot_history VALUES (?, ?, ?, ?, ?)", current.id, current.version, current.manifest, current.aggregate_hash, current.updated_at);
      db.run("DELETE FROM snapshot_history WHERE snapshot_id = ? AND version <= ?", current.id, current.version - HISTORY);
    }
    db.run(
      `INSERT INTO snapshots VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET version = excluded.version,
         aggregate_hash = excluded.aggregate_hash, manifest = excluded.manifest, file_count = excluded.file_count,
         total_size = excluded.total_size, updated_at = excluded.updated_at`,
      result.snapshotId, userId, pending.game_key, result.version, result.aggregateHash, pending.manifest, result.fileCount, result.totalSizeBytes, current?.created_at ?? now, now,
    );
    db.run("UPDATE pending_snapshots SET committed = ? WHERE id = ?", JSON.stringify(result), pending.id);
    return result;
  });
});

// ---- memory cards of the emulators

const EMULATION = "/profile/emulation-saves";
const record = (row: Row) => ({
  id: row.id, platform: row.platform, emulator: row.emulator, saveKind: row.save_kind, saveIdentity: row.save_identity, artifactLengthInBytes: row.size,
  shop: row.shop, objectId: row.object_id, fileName: null, hostname: null, localLastModifiedAt: null, label: null, metadata: null,
  ...parseJson<Row>(row.details, {}).shown, lastUploadedAt: row.uploaded_at, createdAt: row.created_at, updatedAt: row.updated_at,
});
const requireSave = (ctx: Ctx) => {
  const row = db.get("SELECT * FROM emulation_saves WHERE id = ? AND user_id = ?", ctx.params.id, requireUser(ctx));
  if (!row) throw new ApiError(404, "emulation-save/not-found");
  return row;
};
route("GET", EMULATION, (ctx) => {
  const where = ["user_id = ?", "file IS NOT NULL"];
  const args = [requireUser(ctx)];
  for (const [name, column] of [["platform", "platform"], ["emulator", "emulator"], ["saveKind", "save_kind"], ["shop", "shop"], ["objectId", "object_id"]] as const) {
    const value = ctx.query.get(name);
    if (value) {
      where.push(`${column} = ?`);
      args.push(value);
    }
  }
  return db.all(`SELECT * FROM emulation_saves WHERE ${where.join(" AND ")} ORDER BY uploaded_at DESC`, ...args).map(record);
});
route("POST", `${EMULATION}/upload-url`, async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const size = body.artifactLengthInBytes;
  if (!Number.isSafeInteger(size) || size <= 0 || size > 1024 ** 3) throw new ApiError(413, "emulation-save/bad-size");
  const names = ["platform", "emulator", "saveKind", "saveIdentity"].map((name) => str(body[name], "emulation-save/bad-request", 500));
  await assertRoom(userId, size);
  const now = nowIso();
  const { id, details } = db.get(
    `INSERT INTO emulation_saves (id, user_id, platform, emulator, save_kind, save_identity, shop, object_id, created_at, updated_at)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT (user_id, platform, emulator, save_kind, save_identity) DO UPDATE SET shop = COALESCE(excluded.shop, shop), object_id = COALESCE(excluded.object_id, object_id)
     RETURNING id, details`,
    longId(), userId, ...names, body.shop ?? null, body.objectId ?? null, now, now,
  )!;
  // The save in place stays until the new one is complete
  const file = `emulation/${userId}/${longId()}`;
  db.run("UPDATE emulation_saves SET details = ? WHERE id = ?", JSON.stringify({ ...parseJson<Row>(details, {}), pending: file }), id);
  return { id, uploadUrl: uploadUrl(ctx.base, file, size) };
});
route("POST", `${EMULATION}/:id/commit`, async (ctx) => {
  const body = await ctx.json();
  const row = requireSave(ctx);
  const details = parseJson<Row>(row.details, {});
  const info = details.pending ? await stat(pathOf(details.pending)).catch(() => null) : null;
  if (!info || info.size !== body.artifactLengthInBytes) throw new ApiError(409, "emulation-save/incomplete");
  const text = (value: unknown) => (typeof value === "string" ? value.slice(0, 500) : null);
  const shown = {
    fileName: text(body.fileName), hostname: text(body.hostname), localLastModifiedAt: body.localLastModifiedAt ?? null,
    label: body.label === undefined ? (details.shown?.label ?? null) : text(body.label), metadata: body.metadata ?? null,
  };
  const now = nowIso();
  db.run("UPDATE emulation_saves SET size = ?, file = ?, details = ?, uploaded_at = ?, updated_at = ? WHERE id = ?", info.size, details.pending, JSON.stringify({ shown }), now, now, row.id);
  return record(requireSave(ctx));
});
route("POST", `${EMULATION}/:id/download-url`, (ctx) => {
  const { file } = requireSave(ctx);
  if (!file) throw new ApiError(404, "emulation-save/not-found");
  return { downloadUrl: downloadUrl(ctx.base, file) };
});
route("PUT", `${EMULATION}/:id`, async (ctx) => {
  const { label } = await ctx.json();
  const row = requireSave(ctx);
  const details = parseJson<Row>(row.details, {});
  details.shown = { ...details.shown, label: typeof label === "string" && label.trim() ? label.trim().slice(0, 200) : null };
  db.run("UPDATE emulation_saves SET details = ?, updated_at = ? WHERE id = ?", JSON.stringify(details), nowIso(), row.id);
  return record(requireSave(ctx));
});
route("DELETE", `${EMULATION}/:id`, (ctx) => {
  db.run("DELETE FROM emulation_saves WHERE id = ?", requireSave(ctx).id);
  return {};
});
