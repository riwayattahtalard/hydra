import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { account, base, call, form, ok, readAuth } from "./setup.ts";

test("signing up needs the code, then opens a session the app can read", async () => {
  const values = { username: "alice", email: "", password: "correct horse", invite: "wrong" };
  const refused = await form("/sign-up", values);
  assert.equal(refused.status, 403);
  assert.match(await refused.text(), /Wrong invitation code/);

  const page = await form("/sign-up", { ...values, invite: "letmein" });
  assert.equal(page.status, 200);
  const auth = readAuth(await page.text());
  assert.equal(auth.workwondersJwt, "");
  assert.ok(auth.expiresIn > 3600);
  const claims = JSON.parse(Buffer.from(auth.accessToken.split(".")[1], "base64url").toString());
  assert.match(claims.userId, /^[A-Za-z0-9]{8}$/);

  const me = await ok({ id: "", name: "", refresh: "", token: auth.accessToken }, "GET", "/profile/me");
  assert.equal(me.id, claims.userId);
  assert.equal(me.subscription.status, "active");

  const again = await form("/sign-up", { ...values, username: "ALICE", invite: "letmein" });
  assert.equal(again.status, 409);
  assert.equal((await form("", { login: "alice", password: "nope nope" })).status, 401);
  readAuth(await (await form("", { login: "Alice", password: "correct horse" })).text());
});

test("tokens: refresh works, forged and wrong-use ones don't", async () => {
  const bob = await account("bob");
  const fresh = await ok(null, "POST", "/auth/refresh", { refreshToken: bob.refresh });
  assert.equal((await ok({ ...bob, token: fresh.accessToken }, "GET", "/profile/me")).username, "bob");
  assert.equal((await call(null, "POST", "/auth/refresh", { refreshToken: "x" })).status, 401);

  const [head, , sign] = bob.token.split(".");
  const other = Buffer.from(JSON.stringify({ userId: bob.id, use: "access", exp: 9e9 })).toString("base64url");
  assert.equal((await call({ ...bob, token: `${head}.${other}.${sign}` }, "GET", "/profile/me")).status, 401);
  const live = await ok(bob, "POST", "/auth/realtime");
  assert.equal((await call({ ...bob, token: live.token }, "GET", "/profile/me")).status, 401);
});

test("a new password needs the current one and signs devices out", async () => {
  const carol = await account("carol");
  assert.equal((await form("/update-password", { token: carol.token, password: "wrong one", newPassword: "another horse" })).status, 401);
  const done = await form("/update-password", { token: carol.token, password: "correct horse", newPassword: "another horse" });
  assert.match(await done.text(), /hydralauncher:\/\/update-account/);
  assert.equal((await call(null, "POST", "/auth/refresh", { refreshToken: carol.refresh })).status, 401);
  assert.equal((await form("", { login: "carol", password: "another horse" })).status, 200);
});

test("pages escape what people type and refuse framing", async () => {
  const page = await form("", { login: `"><script>alert(1)</script>`, password: "x" });
  const html = await page.text();
  assert.ok(!html.includes("<script>alert"));
  assert.equal(page.headers.get("x-frame-options"), "DENY");
  assert.match(await (await fetch(`${base}/account?lng=fr-FR`)).text(), /Se connecter/);
});

test("too many wrong passwords are slowed down", async () => {
  const codes = [];
  for (let i = 0; i < 14; i++) codes.push((await form("", { login: "nobody", password: "wrong one" })).status);
  assert.ok(codes.includes(429));
});

test("profile images are uploaded, limited to their size, and replaced", async () => {
  const dan = await account("dan");
  const bytes = Buffer.from("not really a png");
  const slot = await ok(dan, "POST", "/presigned-urls/profile-image", { imageExt: "png", imageLength: bytes.length });
  assert.equal((await call(dan, "PATCH", "/profile", { profileImageUrl: slot.profileImageUrl })).status, 400, "not uploaded yet");
  assert.equal((await fetch(slot.presignedUrl, { method: "PUT", body: Buffer.concat([bytes, bytes]) })).status, 413);
  assert.equal((await fetch(slot.presignedUrl.replace("size=", "size=9"), { method: "PUT", body: bytes })).status, 403);
  assert.equal((await fetch(slot.presignedUrl, { method: "PUT", body: bytes })).status, 200);
  const me = await ok(dan, "PATCH", "/profile", { profileImageUrl: slot.profileImageUrl, displayName: "Dan D.", bio: `<b onclick="x">hi</b><script>x</script>` });
  assert.equal(me.profileImageUrl, slot.profileImageUrl);
  assert.equal(me.bio, "<b>hi</b>");
  assert.equal(await (await fetch(me.profileImageUrl)).text(), bytes.toString());
  await ok(dan, "PATCH", "/profile", { profileImageUrl: null });
  assert.equal((await fetch(slot.profileImageUrl)).status, 404);
  assert.equal((await call(dan, "POST", "/presigned-urls/profile-image", { imageExt: "svg", imageLength: 5 })).status, 400);
});
