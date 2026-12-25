import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { WebSocket } from "ws";
import { account, base, call, ok, type Account } from "./setup.ts";

async function live(user: Account) {
  const { token, url } = await ok(user, "POST", "/auth/realtime");
  assert.equal(url, `${base.replace("http", "ws")}/realtime`);
  const socket = new WebSocket(url, { headers: { Authorization: `Bearer ${token}` } });
  const events: any[] = [];
  const waiting = new Set<() => void>();
  socket.on("message", (data) => {
    events.push(JSON.parse(data.toString()));
    waiting.forEach((check) => check());
  });
  await new Promise((done, fail) => socket.once("open", done).once("error", fail));
  const next = (name: string) =>
    new Promise<any>((done, fail) => {
      const timer = setTimeout(() => fail(new Error(`no ${name} in ${events.map((e) => e.event)}`)), 3000);
      const check = () => {
        const at = events.findIndex((event) => event.event === name);
        if (at < 0) return;
        clearTimeout(timer);
        waiting.delete(check);
        done(events.splice(at, 1)[0].payload);
      };
      waiting.add(check);
      check();
    });
  return { next, close: () => socket.terminate() };
}
async function befriend(a: Account, b: Account) {
  await ok(a, "POST", "/profile/friend-requests", { friendCode: b.id });
  await ok(b, "PATCH", `/profile/friend-requests/${a.id}`, { requestState: "ACCEPTED" });
}

test("friends: request, accept, presence, what they play, chat", async () => {
  const [ana, ben] = [await account("ana"), await account("ben")];
  const benLive = await live(ben);
  assert.equal((await call(ana, "POST", `/profile/chats/${ben.id}/messages`, { clientNonce: "n", body: "hi" })).body.message, "chat/not-friends");
  await ok(ana, "POST", "/profile/friend-requests", { friendCode: ben.id });
  assert.deepEqual(await benLive.next("friendRequest"), { senderId: ana.id });
  assert.equal((await ok(ben, "GET", "/profile/friend-requests"))[0].type, "RECEIVED");
  assert.equal((await ok(ana, "GET", "/profile/friend-requests"))[0].type, "SENT");
  const profile = await ok(ana, "GET", `/users/${ben.id}`);
  assert.deepEqual([profile.relation.AId, profile.relation.BId, profile.relation.status], [ana.id, ben.id, "PENDING"]);
  assert.equal((await call(ana, "PATCH", `/profile/friend-requests/${ben.id}`, { requestState: "ACCEPTED" })).status, 404, "one's own request");
  await ok(ben, "PATCH", `/profile/friend-requests/${ana.id}`, { requestState: "ACCEPTED" });

  const notes = await ok(ana, "GET", "/profile/notifications?filter=all&take=20&skip=0");
  // Newest first, whatever the badge earned at the same moment
  const accepted = notes.notifications.find((note: any) => note.type !== "BADGE_RECEIVED");
  assert.deepEqual([accepted.type, accepted.variables.accepterDisplayName, notes.pagination.hasMore], ["FRIEND_REQUEST_ACCEPTED", "ben", false]);

  const anaLive = await live(ana);
  while (!(await benLive.next("friendPresence")).isOnline);
  await ok(ana, "PUT", "/profile/games/steam/620", { playTimeDeltaInSeconds: 0, lastTimePlayed: new Date().toISOString() });
  assert.equal((await benLive.next("friendGameSession")).gameTitle, "Portal 2");
  const friends = await ok(ben, "GET", "/profile/friends?take=12&skip=0");
  assert.deepEqual([friends.onlineFriends, friends.friends[0].currentGame.title], [1, "Portal 2"]);

  const sent = await ok(ana, "POST", `/profile/chats/${ben.id}/messages`, { clientNonce: "n1", body: "hello" });
  assert.deepEqual(await ok(ana, "POST", `/profile/chats/${ben.id}/messages`, { clientNonce: "n1", body: "hello" }), sent);
  const received = await benLive.next("chatMessage");
  assert.deepEqual([received.senderId, received.recipientId, received.seq, received.body], [ana.id, ben.id, 1, "hello"]);
  assert.equal((await ok(ben, "GET", "/profile/chats/unread")).totalUnread, 1);
  await ok(ben, "POST", `/profile/chats/${ana.id}/messages`, { clientNonce: "n1", body: "hey", replyToSeq: 1 });
  assert.equal((await ok(ben, "POST", `/profile/chats/${ana.id}/read`, { seq: 2 })).unreadCount, 0);
  await ok(ana, "PUT", `/profile/chats/${ben.id}/messages/2/reaction`, { emoji: "👍" });
  assert.equal((await benLive.next("chatReaction")).emoji, "👍");
  await ok(ana, "POST", `/profile/chats/${ben.id}/typing`, {});
  assert.deepEqual(await benLive.next("chatTyping"), { senderId: ana.id });
  const page = await ok(ana, "GET", `/profile/chats/${ben.id}/messages?take=1`);
  assert.deepEqual([page.messages[0].seq, page.messages[0].replyTo.body, page.hasMore, page.canSend], [2, "hello", true, true]);
  assert.equal((await ok(ana, "GET", "/profile/chats")).conversations[0].friend.displayName, "ben");

  // A block ends it, and the person is no longer there
  await ok(ben, "POST", `/users/${ana.id}/block`);
  assert.equal((await call(ana, "GET", `/users/${ben.id}`)).status, 404);
  assert.equal((await call(ana, "POST", `/profile/chats/${ben.id}/messages`, { clientNonce: "n2", body: "?" })).status, 403);
  assert.equal((await call(ana, "POST", "/profile/friend-requests", { friendCode: ben.id })).status, 404);
  assert.equal((await ok(ben, "GET", "/profile/blocks?take=12&skip=0")).totalBlocks, 1);
  anaLive.close();
  benLive.close();
});

test("a chat stays between its two people", async () => {
  const [a, b, c] = [await account("cleo"), await account("dora"), await account("eli")];
  await befriend(a, b);
  await befriend(a, c);
  await ok(a, "POST", `/profile/chats/${b.id}/messages`, { clientNonce: "x", body: "secret" });
  assert.deepEqual((await ok(c, "GET", "/profile/chats")).conversations, []);
  assert.deepEqual((await ok(c, "GET", `/profile/chats/${a.id}/messages`)).messages, []);
});

test("a private profile only opens to its owner, a friends one to friends", async () => {
  const [a, b] = [await account("fay"), await account("gus")];
  await ok(a, "POST", "/profile/games", { objectId: "400", shop: "steam", playTimeInMilliseconds: 1000 });
  assert.equal((await ok(b, "GET", `/users/${a.id}/library`)).totalCount, 1);
  await ok(a, "PUT", "/profile/games/steam/400/hide");
  assert.equal((await ok(b, "GET", `/users/${a.id}/library`)).totalCount, 0);
  await ok(a, "DELETE", "/profile/games/steam/400/hide");
  await ok(a, "PATCH", "/profile", { profileVisibility: "FRIENDS" });
  assert.equal((await call(b, "GET", `/users/${a.id}/library`)).status, 403);
  assert.deepEqual((await ok(b, "GET", `/users/${a.id}`)).libraryGames, []);
  await befriend(a, b);
  assert.equal((await ok(b, "GET", `/users/${a.id}/library`)).totalCount, 1);
  assert.equal((await ok(b, "GET", `/users/${a.id}/stats`)).totalPlayTimeInSeconds.value, 1);
  await ok(a, "PATCH", "/profile", { profileVisibility: "PRIVATE" });
  assert.equal((await call(b, "GET", `/users/${a.id}/stats`)).status, 403);
  assert.equal((await call(null, "GET", `/users/${a.id}/games/achievements?shop=steam&objectId=400`)).status, 403);
});

test("reviews: one each, cleaned, voted on, answered", async () => {
  const [a, b] = [await account("hal"), await account("ida")];
  const path = "/games/steam/400/reviews";
  assert.equal((await ok(a, "GET", `${path}/check`)).hasReviewed, false);
  const { id } = await ok(a, "POST", path, { reviewHtml: `<p>Great<img src=x onerror=alert(1)></p>`, score: 5 });
  assert.equal((await call(a, "POST", path, { reviewHtml: "again", score: 1 })).status, 409);
  assert.equal((await call(b, "POST", path, { reviewHtml: "<p> </p>", score: 1 })).status, 400);
  assert.deepEqual(await ok(b, "PUT", `${path}/${id}/upvote`), { upvotes: 1, downvotes: 0 });
  assert.deepEqual(await ok(b, "PUT", `${path}/${id}/upvote`), { upvotes: 0, downvotes: 0 });
  assert.deepEqual(await ok(b, "PUT", `${path}/${id}/downvote`), { upvotes: 0, downvotes: 1 });
  const answer = await ok(b, "POST", `${path}/${id}/answers`, { answerHtml: "Agreed" });
  const { reviews, totalCount } = await ok(b, "GET", `${path}?take=20&skip=0&sortBy=newest`);
  assert.deepEqual([totalCount, reviews[0].reviewHtml, reviews[0].hasDownvoted, reviews[0].answers[0].answerHtml], [1, "<p>Great</p>", true, "Agreed"]);
  assert.equal((await ok(a, "GET", "/profile/notifications/count")).count, 3, "an upvote, an answer, and the badge of a first review");
  assert.equal((await ok(null, "GET", "/games/steam/400/stats")).averageScore, 5);
  assert.equal((await call(a, "DELETE", `${path}/${id}/answers/${answer.id}`)).status, 403);
  assert.equal((await call(b, "DELETE", `${path}/${id}`)).status, 403);
  await ok(a, "DELETE", `${path}/${id}`);
  assert.equal((await ok(a, "GET", `/users/${a.id}/reviews`)).totalCount, 0);
});

test("the live connection wants its own token", async () => {
  const user = await account("jan");
  const socket = new WebSocket(`${base.replace("http", "ws")}/realtime`, { headers: { Authorization: `Bearer ${user.token}` } });
  const status = await new Promise((done) => socket.once("unexpected-response", (_req, res) => done(res.statusCode)).once("open", () => done("open")).on("error", () => {}));
  assert.equal(status, 401);
});

test("a profile's library tells the ports from the console games", async () => {
  const a = await account("nadia");
  for (const [shop, objectId] of [["steam", "400"], ["launchbox", "12"], ["launchbox", "ext_longshot"], ["launchbox", "extra"]]) {
    await ok(a, "POST", "/profile/games", { objectId, shop });
  }
  const ids = async (query: string) => {
    const { library, totalCount } = await ok(a, "GET", `/users/${a.id}/library?${query}`);
    assert.equal(totalCount, library.length);
    return library.map((game: { objectId: string }) => game.objectId).sort();
  };
  assert.deepEqual(await ids("shop=launchbox&ports=only"), ["ext_longshot"]);
  assert.deepEqual(await ids("shop=launchbox&ports=none"), ["12", "extra"]);
  assert.deepEqual(await ids("shop=launchbox"), ["12", "ext_longshot", "extra"]);
  assert.equal((await ids("")).length, 4);
});
