import "./env.ts";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { cleanUp } from "../src/cleanup.ts";
import { account, call, db, ok, type Account } from "./setup.ts";

const hash = (text: string) => createHash("sha256").update(text).digest("hex");
const file = (name: string, content: string) => ({
  variantId: hash("variant"), rawPath: "<home>/save", relativePath: name, hash: hash(content), sizeBytes: content.length, lastModifiedAt: "2026-12-01T00:00:00.000Z",
});
const prepare = (user: Account, baseVersion: number, files: object[], snapshotHash = hash(JSON.stringify(files))) =>
  call(user, "POST", "/profile/cloud-saves/prepare-snapshot", {
    shop: "steam", objectId: "400", platform: "windows", hostname: "pc", snapshotHash, baseVersion, customPathRawPaths: [], variants: [{ variantId: hash("variant"), kind: "default" }], files,
  });
const commit = (user: Account, pendingSnapshotId: string) => call(user, "POST", "/profile/cloud-saves/commit-snapshot", { pendingSnapshotId });
const put = (url: string, body: string, headers = {}) => fetch(url, { method: "PUT", body, headers });

test("a cloud save goes up, comes back whole, and refuses a stale version", async () => {
  const user = await account("judy");
  const files = [file("a.sav", "one"), file("b.sav", "two")];
  const first = (await prepare(user, 0, files)).body;
  assert.deepEqual(Object.keys(first).sort(), ["files", "pendingSnapshotId", "snapshotHash"]);
  const [a, b] = first.files;
  assert.deepEqual(Object.keys(a).sort(), ["rawPath", "relativePath", "requiredHeaders", "status", "uploadUrl", "variantId"]);
  assert.deepEqual(a.requiredHeaders, { "Content-Length": "3", "x-amz-checksum-sha256": createHash("sha256").update("one").digest("base64") });

  assert.equal((await commit(user, first.pendingSnapshotId)).body.message, "game/cloud-save-pending-snapshot-incomplete");
  assert.equal((await put(a.uploadUrl, "bad")).status, 400, "another content is refused");
  for (const [target, content] of [[a, "one"], [b, "two"]]) assert.equal((await put(target.uploadUrl, content, { "x-amz-checksum-sha256": target.requiredHeaders["x-amz-checksum-sha256"] })).status, 200);
  const done = (await commit(user, first.pendingSnapshotId)).body;
  assert.deepEqual(Object.keys(done).sort(), ["aggregateHash", "fileCount", "snapshotId", "totalSizeBytes", "version"]);
  assert.deepEqual([done.version, done.fileCount, done.totalSizeBytes, done.aggregateHash], [1, 2, 6, first.snapshotHash]);
  assert.deepEqual((await commit(user, first.pendingSnapshotId)).body, done, "sent again, the same answer");

  // The next one only uploads what changed
  const second = (await prepare(user, 1, [files[0]!, file("b.sav", "two!")])).body;
  assert.deepEqual(second.files.map((f: any) => f.status), ["skip", "upload"]);
  assert.deepEqual(Object.keys(second.files[0]).sort(), ["rawPath", "relativePath", "status", "variantId"]);
  await put(second.files[1].uploadUrl, "two!");
  assert.equal((await commit(user, second.pendingSnapshotId)).body.version, 2);
  assert.equal((await prepare(user, 1, files)).status, 409, "from the first version");

  const query = "shop=steam&objectId=400";
  const [snapshot] = await ok(user, "GET", `/profile/cloud-saves/snapshots?${query}`);
  assert.deepEqual(Object.keys(snapshot).sort(), ["aggregateHash", "createdAt", "fileCount", "id", "totalSizeBytes", "updatedAt", "version"]);
  assert.equal(snapshot.id, done.snapshotId);
  const manifest = await ok(user, "GET", `/profile/cloud-saves/snapshot-restore-manifest?snapshotId=${snapshot.id}`);
  assert.deepEqual(manifest.snapshot, { id: snapshot.id, version: 2, shop: "steam", objectId: "400" });
  const urls = await ok(user, "GET", `/profile/cloud-saves/snapshot-download-urls?snapshotId=${snapshot.id}`);
  assert.equal(await (await fetch(urls[1].downloadUrl)).text(), "two!");
  assert.equal((await fetch(urls[1].downloadUrl.replace(/sign=.{4}/, "sign=AAAA"))).status, 403);

  const stranger = await account("mallory");
  assert.equal((await call(stranger, "GET", `/profile/cloud-saves/snapshot-download-urls?snapshotId=${snapshot.id}`)).status, 404);
  assert.equal((await commit(stranger, second.pendingSnapshotId)).status, 404);

  // Cleaning up keeps what a version kept still uses, then lets go of all of it
  assert.equal(await cleanUp(-1), 0);
  await ok(user, "DELETE", `/profile/cloud-saves/snapshots?${query}`);
  db.run("DELETE FROM pending_snapshots");
  assert.equal(await cleanUp(-1), 3);
});

test("an account can't go over its room", async () => {
  const user = await account("oscar");
  assert.equal((await prepare(user, 0, [{ ...file("big", "x"), sizeBytes: 2 * 1024 * 1024 }])).body.message, "storage/quota-reached");
});

test("memory cards: the old one stays until the new one is complete", async () => {
  const user = await account("peggy");
  const slot = (size: number) => ok(user, "POST", "/profile/emulation-saves/upload-url", { platform: "ps2", emulator: "pcsx2", saveKind: "memory-card", saveIdentity: "Mcd001", artifactLengthInBytes: size, shop: "launchbox", objectId: "7" });
  const list = () => ok(user, "GET", "/profile/emulation-saves?platform=ps2&emulator=pcsx2&saveKind=memory-card&shop=launchbox&objectId=7");
  const send = async (content: string) => {
    const { id, uploadUrl } = await slot(content.length);
    await put(uploadUrl, content);
    return ok(user, "POST", `/profile/emulation-saves/${id}/commit`, { saveKind: "memory-card", artifactLengthInBytes: content.length, fileName: "Mcd001.ps2", hostname: "pc", localLastModifiedAt: "2026-12-01T00:00:00.000Z", label: "Mine" });
  };
  const first = await send("card");
  assert.deepEqual([first.fileName, first.label, first.artifactLengthInBytes], ["Mcd001.ps2", "Mine", 4]);
  await slot(9);
  const { downloadUrl } = await ok(user, "POST", `/profile/emulation-saves/${first.id}/download-url`);
  assert.equal(await (await fetch(downloadUrl)).text(), "card");
  assert.equal((await send("card two")).id, first.id);
  assert.equal((await list()).length, 1);
  assert.equal((await ok(user, "PUT", `/profile/emulation-saves/${first.id}`, { label: "Renamed" })).label, "Renamed");
  await ok(user, "DELETE", `/profile/emulation-saves/${first.id}`);
  assert.deepEqual(await list(), []);
});
