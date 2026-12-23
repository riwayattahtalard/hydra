// The server the app runs on this PC, then its move to an empty one.

import { base, call, db, form, ok, readAuth, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync } from "node:fs";
import { request } from "node:http";
import { createServer, type AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

const probe = createServer().listen(0, "127.0.0.1");
await new Promise((done) => probe.once("listening", done));
const { port } = probe.address() as AddressInfo;
await new Promise((done) => probe.close(done));

const pc = `http://127.0.0.1:${port}`;
const run = [`--disable-warning=ExperimentalWarning`];
const env = {
  ...process.env, DATA_DIR: mkdtempSync(join(tmpdir(), "marelle-pc-")), LOCAL: "1", HOST: "127.0.0.1", PORT: String(port), SERVER_ID: "abc123", INVITE_CODE: "",
};
const child = spawn(process.execPath, [...run, "src/main.ts"], { env, stdio: ["pipe", "ignore", "inherit"] });
const gone = new Promise<number | null>((done) => child.once("exit", done));
after(() => child.kill());
for (let tries = 0; ; tries++) {
  if (await fetch(`${pc}/health`).then((answer) => answer.ok, () => false)) break;
  assert.ok(tries < 100, "the server didn't start");
  await sleep(100);
}
const onPc = async (token: string, method: string, path: string, body?: unknown) => {
  const answer = await fetch(pc + path, { method, body: body === undefined ? undefined : JSON.stringify(body), headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" } });
  assert.ok(answer.ok, `${method} ${path}: ${answer.status}`);
  return answer.status === 204 ? null : ((await answer.json()) as any);
};
const move = (code: string, address = base) => {
  // Not spawnSync: the server that takes it in runs in this process
  const cli = spawn(process.execPath, [...run, "src/cli.ts", "move", address], { env: { ...env, MOVE_CODE: code }, stdio: ["ignore", "pipe", "pipe"] });
  let said = "";
  cli.stdout.on("data", (text) => (said += text));
  cli.stderr.on("data", (text) => (said += text));
  return new Promise<{ code: number | null; said: string }>((done) => cli.once("close", (exit) => done({ code: exit, said })));
};

let auth: { accessToken: string; refreshToken: string };

test("on this PC, an account needs no invitation", async () => {
  assert.deepEqual(await (await fetch(`${pc}/`)).json(), { name: "marelle-server", version: "0.2.0", id: "abc123", empty: true });
  const page = await (await fetch(`${pc}/account?lng=fr`)).text();
  assert.match(page, /Créer un compte/);
  assert.doesNotMatch(page, /name="invite"/);
  const answer = await fetch(`${pc}/account/sign-up`, { method: "POST", body: new URLSearchParams({ username: "marelle", password: "correct horse" }), headers: { Origin: pc } });
  auth = readAuth(await answer.text());
  assert.match(await (await fetch(`${pc}/account?lng=fr`)).text(), /name="login"/);
});

test("a web page can't use it", async () => {
  assert.equal((await fetch(`${pc}/health`, { headers: { Origin: "https://example.org" } })).status, 403);
  const status = await new Promise((done) => request({ port, host: "127.0.0.1", path: "/health", headers: { Host: "evil.example.org" } }, (answer) => done(answer.resume().statusCode)).end());
  assert.equal(status, 403);
});

test("an account, its library and its files move to an empty server", async () => {
  await onPc(auth.accessToken, "POST", "/profile/games", { shop: "steam", objectId: "400", playTimeInMilliseconds: 5000 });
  const bytes = Buffer.from("89504e470d0a1a0a", "hex");
  const { presignedUrl, url } = await onPc(auth.accessToken, "POST", "/presigned-urls/profile-image", { imageExt: "png", imageLength: bytes.length }).then((answer) => ({ presignedUrl: answer.presignedUrl, url: answer.profileImageUrl ?? answer.url }));
  assert.equal((await fetch(presignedUrl, { method: "PUT", body: bytes })).status, 200);
  await onPc(auth.accessToken, "PATCH", "/profile", { profileImageUrl: url });

  const refused = await move("wrong");
  assert.equal(refused.code, 1);
  assert.match(refused.said, /move\/bad-code/);
  assert.match((await move("letmein", "http://127.0.0.1:9")).said, /move\/unreachable/);
  assert.equal((await ok(null, "GET", "/")).empty, true);

  const done = await move("letmein");
  assert.equal(done.code, 0, done.said);
  const root = await ok(null, "GET", "/");
  assert.deepEqual([root.id, root.empty], ["abc123", false]);

  // The same session, without signing in again
  const me: Account = { id: "", name: "marelle", token: auth.accessToken, refresh: auth.refreshToken };
  const profile = await ok(me, "GET", "/profile/me");
  assert.equal(profile.username, "marelle");
  assert.ok(profile.profileImageUrl.startsWith(`${base}/images/`), profile.profileImageUrl);
  assert.deepEqual(Buffer.from(await (await fetch(profile.profileImageUrl)).arrayBuffer()), bytes);
  assert.ok((await ok(me, "POST", "/auth/refresh", { refreshToken: auth.refreshToken })).accessToken);
  const games = await ok(me, "GET", "/profile/games");
  assert.equal((games.games ?? games).length, 1);
  assert.deepEqual(db.all("PRAGMA foreign_key_check"), []);
  assert.match(await (await form("", { login: "marelle", password: "correct horse" })).text(), /hydralauncher:\/\/auth/);
});

test("a server in use takes nothing in", async () => {
  assert.match((await move("letmein")).said, /move\/not-empty/);
  const hash = createHash("sha256").update("x").digest("hex");
  assert.equal((await call(null, "PUT", `/move/file?key=images/a/b.png&size=1&hash=${hash}`)).status, 403);
  assert.equal(db.get("SELECT COUNT(*) AS n FROM users")!.n, 1);
});

test("it stops with the app", async () => {
  child.stdin!.end();
  assert.equal(await gone, 0);
});
