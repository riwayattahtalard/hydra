import { account, base, call, db, ok, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { cleanUp } from "../src/cleanup.ts";
import { measure } from "../src/pictures.ts";

/** The start of a JPEG of that size: all the server reads. */
const jpeg = (width: number, height: number) =>
  Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, height >> 8, height & 255, width >> 8, width & 255, 1, 1, 0x11, 0]);
const gif = Buffer.concat([Buffer.from("GIF89a"), Buffer.from([20, 0, 10, 0, 0, 0, 0])]);
const put = async (url: string, bytes: Buffer) => (await fetch(url, { method: "PUT", headers: { "Content-Type": "image/jpeg" }, body: new Uint8Array(bytes) })).status;
async function befriend(a: Account, b: Account) {
  await ok(a, "POST", "/profile/friend-requests", { friendCode: b.id });
  await ok(b, "PATCH", `/profile/friend-requests/${a.id}`, { requestState: "ACCEPTED" });
}
const [ana, ben, eve] = [await account("ana"), await account("ben"), await account("eve")];
await befriend(ana, ben);
const inventory = await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "620" });

async function share(clientId: string, more: object = {}) {
  const [image, thumbnail] = [jpeg(1920, 1080), jpeg(480, 270)];
  const reserved = await ok(ana, "POST", "/presigned-urls/screenshot", {
    clientId, quality: "CLOUD", imageLength: image.length, thumbnailLength: thumbnail.length, width: 1, height: 1, shop: "steam", objectId: "620",
    capturedAt: 1_700_000_000_000, isSpoiler: false, visibility: "PUBLIC", ...more,
  });
  assert.equal((await call(ana, "POST", `/profile/screenshots/${reserved.id}/complete`)).body.code, "screenshots/upload-incomplete");
  assert.deepEqual([await put(reserved.presignedUrl, image), await put(reserved.thumbnailPresignedUrl, thumbnail)], [200, 200]);
  assert.equal((await ok(ana, "POST", `/profile/screenshots/${reserved.id}/complete`)).moderationStatus, "APPROVED");
  return reserved.id as string;
}

test("sizes are read from the file itself", () => {
  assert.deepEqual(measure(jpeg(640, 360)), { type: "image/jpeg", width: 640, height: 360 });
  assert.deepEqual(measure(gif), { type: "image/gif", width: 20, height: 10 });
  assert.equal(measure(Buffer.from("<html>")), null);
  assert.equal(measure(Buffer.from([0xff, 0xd8, 0xff])), null);
});

test("screenshots: shared, seen by the right people, liked and commented", async () => {
  const open = await share("c-1");
  const friends = await share("c-2", { visibility: "FRIENDS", description: "  Regarde  ", capturedAt: 1_700_000_100_000 });
  await share("c-3", { visibility: "PRIVATE", shop: "custom", objectId: "x", customGameTitle: "Mon jeu" });
  assert.equal((await call(ana, "POST", "/presigned-urls/screenshot", { clientId: "c-1", shop: "steam", imageLength: 1, thumbnailLength: 1 })).body.code, "screenshots/already-uploaded");

  const wall = `/users/${ana.id}/screenshots`;
  const own = await ok(ana, "GET", `${wall}?take=2&sort=recent`);
  assert.deepEqual([own.total, own.items.length, own.nextCursor], [3, 2, "2"]);
  assert.equal((await ok(ana, "GET", `${wall}?take=2&cursor=2`)).items.length, 1);
  const seen = async (who: Account | null) => (await ok(who, "GET", wall)).items.map((item: any) => item.id);
  assert.deepEqual([await seen(ben), await seen(eve), await seen(null)], [[friends, open], [open], [open]]);
  const inGame = async (who: Account | null) => (await ok(who, "GET", "/games/steam/620/screenshots?take=24&sort=recent")).total;
  assert.deepEqual([await inGame(ana), await inGame(ben), await inGame(eve), await inGame(null)], [2, 2, 1, 1]);
  assert.deepEqual((await ok(ana, "GET", `${wall}/games`)).items.map((item: any) => [item.shop, item.objectId, item.title, item.count]), [["steam", "620", "Portal 2", 2], ["custom", null, "Mon jeu", 1]]);
  const one = await ok(ben, "GET", `${wall}/${friends}`);
  assert.deepEqual([one.width, one.height, one.description, one.gameTitle, one.canComment, one.likedByMe], [1920, 1080, "Regarde", "Portal 2", true, false]);
  assert.equal((await fetch(one.imageUrl)).headers.get("content-type"), "image/jpeg");
  assert.equal((await fetch(one.imageUrl.replace(/sign=(.)/, (_: string, first: string) => `sign=${first === "A" ? "B" : "A"}`))).status, 403);
  assert.equal((await call(eve, "GET", `${wall}/${friends}`)).body.code, "screenshots/private");

  assert.deepEqual(await ok(ben, "POST", `${wall}/${open}/like`), { likedByMe: true, likeCount: 1 });
  assert.deepEqual(await ok(eve, "POST", `${wall}/${open}/like`), { likedByMe: true, likeCount: 2 });
  assert.equal((await ok(ben, "GET", `${wall}?sort=top`)).items[0].id, open);
  const likes = (await ok(ana, "GET", "/profile/notifications?take=20")).notifications.filter((note: any) => note.type === "SCREENSHOT_LIKE");
  assert.deepEqual(likes.map((note: any) => [note.variables.likeCount, note.variables.gameTitle, note.variables.screenshotId]), [["2", "Portal 2", open]]);
  assert.equal((await ok(ben, "POST", `${wall}/${open}/like`)).likedByMe, false);

  const comments = `${wall}/${open}/comments`;
  const said = await ok(ben, "POST", comments, { bodyHtml: "<p>Joli <script>x</script><b>coup</b></p>" });
  assert.deepEqual([said.bodyHtml, said.isOwn, said.canDelete, said.author.id], ["<p>Joli <b>coup</b></p>", true, true, ben.id]);
  assert.equal((await call(ben, "POST", comments, { bodyHtml: "<p> </p>" })).status, 400);
  assert.equal((await call(eve, "PATCH", `${comments}/${said.id}`, { bodyHtml: "no" })).status, 403);
  assert.ok((await ok(ben, "PATCH", `${comments}/${said.id}`, { bodyHtml: "<p>Mieux</p>" })).editedAt);
  assert.deepEqual(await ok(ana, "PUT", `${comments}/${said.id}/upvote`), { upvotes: 1, downvotes: 0 });
  assert.deepEqual(await ok(ana, "PUT", `${comments}/${said.id}/downvote`), { upvotes: 0, downvotes: 1 });
  const listed = await ok(ana, "GET", `${comments}?take=20&sort=top`);
  assert.deepEqual([listed.total, listed.items[0].myVote, listed.items[0].isOwn, listed.items[0].canDelete], [1, "DOWNVOTE", false, true]);

  await ok(ana, "PATCH", "/profile", { screenshotCommentsPolicy: "FRIENDS" });
  assert.equal((await call(eve, "POST", comments, { bodyHtml: "hi" })).body.code, "screenshots/comment-not-allowed");
  await ok(ana, "PATCH", `/profile/screenshots/${open}`, { commentsEnabled: false, isSpoiler: true });
  assert.equal((await call(ben, "POST", comments, { bodyHtml: "hi" })).body.code, "screenshots/comments-disabled");

  assert.equal((await call(ana, "POST", `${wall}/${open}/report`, { reason: "spam" })).body.code, "screenshots/cannot-report-own");
  await ok(eve, "POST", `${wall}/${open}/report`, { reason: "spam" });
  assert.equal((await call(eve, "POST", `${wall}/${open}/report`, { reason: "spam" })).body.code, "screenshots/already-reported");
  await ok(eve, "POST", `${comments}/${said.id}/report`, { reason: "hate" });

  await ok(ana, "PATCH", "/profile", { screenshotsVisibility: "FRIENDS" });
  assert.deepEqual((await ok(eve, "GET", wall)).hiddenReason, "FRIENDS_ONLY");
  assert.equal(await inGame(eve), 0);
  await ok(ana, "PUT", "/profile/games/steam/620/hide");
  assert.deepEqual(await seen(ben), []);
  await ok(ana, "DELETE", "/profile/games/steam/620/hide");
  await ok(ana, "DELETE", `${comments}/${said.id}`);
  await ok(ana, "DELETE", `/profile/screenshots/${open}`);
  assert.equal((await fetch(one.thumbnailUrl)).status, 200, "the others stay");
  assert.equal((await ok(ana, "GET", wall)).total, 2);
});

test("souvenirs: reserved, sent, named by the achievements, then shown", async () => {
  await ok(ana, "PATCH", "/profile", { profileVisibility: "PUBLIC", souvenirsVisibility: "PUBLIC" });
  const picture = jpeg(1280, 720);
  const reserve = () => ok(ana, "POST", "/presigned-urls/achievement-image", { imageExt: "jpg", imageLength: picture.length, remoteGameId: inventory.id, clientId: "s-1" });
  const first = await reserve();
  assert.equal(first.status, "pending");
  const send = (souvenir: object) => call(ana, "PUT", "/profile/games/achievements", { id: inventory.id, achievements: [{ name: "RARE", unlockTime: 1_700_000_000_000 }], souvenirs: [souvenir] });
  const souvenir = { clientId: "s-1", capturedAt: 1_700_000_000_000, achievementNames: ["RARE"], imageKey: first.imageKey };
  assert.equal((await send(souvenir)).body.code, "achievements/souvenir-upload-deleted");
  assert.equal(await put(first.presignedUrl, picture), 200);
  assert.deepEqual([(await reserve()).status, (await reserve()).imageKey], ["uploaded", first.imageKey]);
  assert.equal((await send({ ...souvenir, imageKey: "private/x/y" })).body.code, "reservation_mismatch");
  const [kept] = (await send(souvenir)).body.souvenirs;
  assert.equal(kept.clientId, "s-1");
  assert.deepEqual((await send(souvenir)).body.souvenirs, [kept], "sent twice, kept once");

  const path = `/users/${ana.id}/souvenirs`;
  const list = await ok(ben, "GET", `${path}?take=24&skip=0&sortBy=rare&shop=steam&shop=epic&language=en`);
  const [item] = list.items;
  assert.deepEqual([list.total, item.id, item.gameTitle, item.primaryAchievementName], [1, kept.id, "Portal 2", "RARE"]);
  assert.deepEqual([item.achievements[0].displayName, item.achievements[0].isRare, item.achievements[0].unlockTime], ["Rare", true, 1_700_000_000_000]);
  assert.equal((await fetch(item.imageUrl)).status, 200);
  assert.deepEqual(await ok(ben, "POST", `${path}/${kept.id}/like`), { likedByMe: true, likeCount: 1 });
  await ok(ben, "POST", `${path}/${kept.id}/report`, { reason: "spam" });
  await ok(ana, "PATCH", `/profile/souvenirs/${kept.id}/visibility`, { visibility: "PRIVATE" });
  assert.equal((await ok(ben, "GET", path)).total, 0);
  assert.equal((await ok(ana, "GET", path)).items[0].likeCount, 1);
  await ok(ana, "PATCH", "/profile", { souvenirsVisibility: "PRIVATE" });
  assert.equal((await ok(ben, "GET", path)).hiddenReason, "PRIVATE");
  assert.equal(await cleanUp(0), 0, "nothing in use is removed");
  await ok(ana, "DELETE", `/profile/souvenirs/${kept.id}`);
  assert.equal((await fetch(item.imageUrl)).status, 404);
});

test("pictures in a chat", async () => {
  const chat = `/profile/chats/${ben.id}`;
  const reserve = async (type: string, bytes: Buffer) => {
    const { id, uploadUrl } = await ok(ana, "POST", `${chat}/attachments`, { contentType: type, size: bytes.length });
    return { id, sent: () => put(uploadUrl, bytes) };
  };
  assert.equal((await call(ana, "POST", `${chat}/attachments`, { contentType: "image/svg+xml", size: 5 })).status, 400);
  assert.equal((await call(ana, "POST", `${chat}/attachments`, { contentType: "image/png", size: 3 * 1024 * 1024 })).status, 413);
  assert.equal((await call(eve, "POST", `${chat}/attachments`, { contentType: "image/png", size: 5 })).status, 403);
  const [photo, moving] = [await reserve("image/jpeg", jpeg(300, 200)), await reserve("image/gif", gif)];
  const attachments = [{ id: moving.id, spoiler: true }, { id: photo.id, spoiler: false }];
  assert.equal((await call(ana, "POST", `${chat}/messages`, { clientNonce: "p1", attachments })).body.code, "chat/attachment-not-found");
  await Promise.all([photo.sent(), moving.sent()]);
  const [first, second] = await Promise.all([1, 2].map(() => ok(ana, "POST", `${chat}/messages`, { clientNonce: "p1", attachments })));
  assert.equal(first.seq, second.seq);
  assert.deepEqual(first.attachments.map((file: any) => [file.contentType, file.width, file.height, file.spoiler]), [["image/gif", 20, 10, true], ["image/jpeg", 300, 200, false]]);
  assert.equal(first.status, undefined);
  assert.equal((await call(ana, "POST", `${chat}/messages`, { clientNonce: "p2", attachments })).status, 404, "a picture is sent once");
  const read = await ok(ben, "GET", `/profile/chats/${ana.id}/messages?take=50`);
  assert.equal((await fetch(read.messages[0].attachments[1].url)).headers.get("content-type"), "image/jpeg");
  const answer = await ok(ben, "POST", `/profile/chats/${ana.id}/messages`, { clientNonce: "p3", body: "Beau", replyToSeq: first.seq });
  assert.deepEqual([answer.replyTo.attachmentCount, answer.attachments], [2, []]);
  assert.equal((await ok(ben, "GET", "/profile/chats")).conversations[0].lastMessage.attachmentCount, 0);
  await ok(ben, "POST", `/profile/chats/${ana.id}/messages/${first.seq}/report`, { reason: "spam" });
});

test("an admin sees what was reported and removes it", async () => {
  db.run("INSERT OR IGNORE INTO admins VALUES (?)", ana.id);
  const shot = await share("c-9");
  await ok(ana, "PATCH", "/profile", { screenshotsVisibility: "PUBLIC" });
  await ok(ben, "POST", `/users/${ana.id}/screenshots/${shot}/report`, { reason: "not_game_screenshot" });
  const signed = await fetch(`${base}/inbox/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login: "ana", password: "correct horse" }) });
  const headers = { cookie: signed.headers.get("set-cookie")!.split(";")[0]!, origin: base, "Accept-Language": "en" };
  const reports = await (await fetch(`${base}/inbox/reports`, { headers })).text();
  assert.match(reports, /not_game_screenshot/);
  assert.equal(reports.match(/<img /g)?.length, 3, "the screenshot and both pictures of the message");
  assert.equal(reports.match(/This content is gone/g)?.length, 3, "a screenshot, a comment and a souvenir deleted since");
  const { id } = db.get("SELECT id FROM feedback WHERE kind LIKE ?", `report screenshot ${shot}%`)!;
  await fetch(`${base}/inbox/reports/${id}`, { method: "POST", redirect: "manual", headers, body: new URLSearchParams({ remove: "1" }) });
  assert.equal((await call(ana, "GET", `/users/${ana.id}/screenshots/${shot}`)).status, 404);
});
