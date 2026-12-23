import { account, base, call, db, ok, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { WebSocket } from "ws";

const owner = await account("owner");
const ana = await account("ana");
const bob = await account("bob");
const WIDGET = `${base}/support/api/v1/widget`;

async function widget(token: string, method: string, path: string, body?: unknown) {
  const multipart = body instanceof FormData;
  const response = await fetch(`${WIDGET}/${path}${path.includes("?") ? "&" : "?"}website_token=marelle&locale=fr`, {
    method, headers: { "X-Auth-Token": token, ...(multipart ? {} : { "Content-Type": "application/json" }) },
    body: body === undefined ? undefined : multipart ? body : JSON.stringify(body),
  });
  const text = await response.text();
  return { status: response.status, body: text ? JSON.parse(text) : null };
}
/** What the app does when it opens support. */
async function start(who: Account) {
  const { identifier, identifierHash } = await ok(who, "GET", "/profile/support-identity");
  const first = await widget("", "POST", "config", {});
  const swapped = await widget(first.body.website_channel_config.auth_token, "PATCH", "contact/set_user", {
    identifier, identifier_hash: identifierHash, name: who.name, custom_attributes: { version: "5.0.2", language: "fr" },
  });
  const token = swapped.body.widget_auth_token as string;
  return { token, room: (await widget(token, "POST", "config", {})).body.contact.pubsub_token as string };
}

/** A room of the live connection, and what comes through it. */
async function join(room: string) {
  const socket = new WebSocket(`${base.replace("http", "ws")}/support/cable`);
  const events: { event: string; data: any }[] = [];
  const type = await new Promise<string>((done, fail) => {
    socket.on("error", fail);
    socket.on("message", (data) => {
      const frame = JSON.parse(String(data));
      if (frame.type === "welcome") socket.send(JSON.stringify({ command: "subscribe", identifier: JSON.stringify({ channel: "RoomChannel", pubsub_token: room }) }));
      else if (/_subscription$/.test(frame.type)) done(frame.type);
      else if (frame.message?.event) events.push(frame.message);
    });
  });
  const wait = async (event: string) => {
    for (let i = 0; i < 100; i++) {
      const found = events.findIndex((entry) => entry.event === event);
      if (found >= 0) return events.splice(found, 1)[0]!.data;
      await new Promise((done) => setTimeout(done, 20));
    }
    throw new Error(`no ${event}`);
  };
  return { type, wait, close: () => socket.close() };
}

async function inbox(name: string) {
  const response = await fetch(`${base}/inbox/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login: name, password: "correct horse" }) });
  const cookie = response.headers.get("set-cookie")?.split(";")[0] ?? "";
  return {
    status: response.status,
    get: async (path: string) => (await fetch(base + path, { headers: { cookie, "Accept-Language": "en" } })).text(),
    post: (path: string, body: FormData | URLSearchParams, origin = base) => fetch(base + path, { method: "POST", redirect: "manual", headers: { cookie, origin }, body }),
  };
}

test("a user and the owner talk, with files, live", async () => {
  const user = await start(ana);
  assert.deepEqual((await widget(user.token, "GET", "conversations")).body, {});
  const live = await join(user.room);
  assert.equal(live.type, "confirm_subscription");

  const form = new FormData();
  form.set("message[content]", "Le jeu ne démarre pas <script>alert(1)</script>");
  form.append("message[attachments][]", new File([new Uint8Array([1, 2, 3])], "écran 1.png", { type: "image/png" }));
  form.append("message[attachments][]", new File(["<html>"], "page.html", { type: "text/html" }));
  const sent = (await widget(user.token, "POST", "messages", form)).body;
  assert.equal(sent.message_type, 0);
  assert.deepEqual(sent.attachments.map((file: any) => [file.file_type, file.file_size]), [["image", 3], ["file", 6]]);
  const picture = await fetch(sent.attachments[0].data_url);
  assert.equal(picture.headers.get("content-type"), "image/png");
  assert.equal((await picture.arrayBuffer()).byteLength, 3);
  assert.match((await fetch(sent.attachments[1].data_url)).headers.get("content-disposition")!, /^attachment/);
  assert.equal((await fetch(sent.attachments[0].data_url.replace("sign=", "sign=x"))).status, 403);
  assert.equal((await live.wait("message.created")).id, sent.id);

  const notes = await ok(owner, "GET", "/profile/notifications");
  assert.equal(notes.notifications[0].type, "SUPPORT_MESSAGE");
  assert.equal(notes.notifications[0].variables.displayName, "ana");
  await widget(user.token, "POST", "messages", { message: { content: "Et aussi…", reply_to: sent.id } });
  assert.equal((await ok(owner, "GET", "/profile/notifications")).notifications.length, 1, "one notification until it is read");

  const desk = await inbox("owner");
  const list = await desk.get("/inbox");
  assert.match(list, /Et aussi…/);
  const id = /href="\/inbox\/(\d+)"/.exec(list)![1]!;
  const page = await desk.get(`/inbox/${id}`);
  assert.match(page, /&#60;script&#62;/);
  assert.ok(!page.includes("<script>alert"));
  assert.equal((await live.wait("presence.update")).users["1"], undefined);

  await desk.post(`/inbox/${id}/typing`, new URLSearchParams());
  assert.equal((await live.wait("conversation.typing_on")).user.name, "owner");
  const answer = new FormData();
  answer.set("text", "Essayez **ceci**");
  answer.append("files", new File(["log"], "notes.txt", { type: "text/plain" }));
  assert.equal((await desk.post(`/inbox/${id}`, answer)).status, 303);
  await live.wait("message.created");
  const answered = await live.wait("message.created");
  assert.deepEqual([answered.message_type, answered.content, answered.sender.name], [1, "Essayez **ceci**", "owner"]);

  await desk.post(`/inbox/${id}/status`, new URLSearchParams({ status: "resolved" }));
  assert.equal((await live.wait("conversation.status_changed")).status, "resolved");
  const survey = await live.wait("message.created");
  assert.equal(survey.content_type, "input_csat");
  assert.equal((await widget(user.token, "PATCH", `messages/${survey.id}`, { message: { submitted_values: { csat_survey_response: { rating: 9 } } } })).status, 400);
  await widget(user.token, "PATCH", `messages/${survey.id}`, { message: { submitted_values: { csat_survey_response: { rating: 5, feedback_message: "Merci" } } } });
  assert.match(await desk.get(`/inbox/${id}`), /5\/5 \(Merci\)/);
  await widget(user.token, "POST", "messages", { message: { content: "Encore moi" } });
  assert.equal((await widget(user.token, "GET", "conversations")).body.status, "open");
  live.close();
});

test("pages of messages, and what was read", async () => {
  const { token } = await start(bob);
  const thread = db.get("SELECT id FROM support_threads WHERE user_id = ?", bob.id)!.id;
  for (let i = 1; i <= 25; i++) db.run("INSERT INTO support_messages (thread_id, type, content, created_at) VALUES (?, 1, ?, ?)", thread, `n${i}`, 1000 + i);
  const last = (await widget(token, "GET", "messages")).body;
  assert.equal(last.payload.length, 20);
  assert.equal(last.payload.at(-1).content, "n25");
  const older = (await widget(token, "GET", `messages?before=${last.payload[0].id}`)).body.payload;
  assert.deepEqual(older.map((entry: any) => entry.content), ["n1", "n2", "n3", "n4", "n5"]);
  assert.equal((await widget(token, "GET", `messages?after=${older[0].id}`)).body.payload.length, 24);
  assert.equal(last.meta.contact_last_seen_at, 0);
  await widget(token, "POST", "conversations/update_last_seen", {});
  assert.ok((await widget(token, "GET", "conversations")).body.contact_last_seen_at > 0);
});

test("nobody reads somebody else's support", async () => {
  const { identifierHash } = await ok(bob, "GET", "/profile/support-identity");
  assert.equal((await widget("nobody", "PATCH", "contact/set_user", { identifier: ana.id, identifier_hash: identifierHash })).status, 401);
  assert.equal((await widget("nobody", "GET", "messages")).status, 401);
  assert.equal((await widget("nonsense", "POST", "config", {})).status, 401);
  const { token, room } = await start(bob);
  assert.equal((await widget(token.replace(bob.id, ana.id), "GET", "messages")).status, 401);
  assert.equal((await join(room.replace(bob.id, ana.id))).type, "reject_subscription");
  assert.equal((await join(token)).type, "reject_subscription");

  assert.equal((await inbox("bob")).status, 403);
  assert.equal((await fetch(`${base}/inbox/1`)).status, 200);
  assert.ok(!(await (await fetch(`${base}/inbox/1`)).text()).includes("Encore moi"));
  const desk = await inbox("owner");
  assert.equal((await desk.post("/inbox/1/status", new URLSearchParams({ status: "resolved" }), "http://evil.example")).status, 403);
  assert.equal((await fetch(`${base}/inbox/1/status`, { method: "POST", headers: { origin: base }, body: new URLSearchParams({ status: "resolved" }) })).status, 401);
  assert.equal((await ok(owner, "GET", "/profile/me")).isAdmin, true);
  assert.equal((await ok(bob, "GET", "/profile/me")).isAdmin, false);
});

test("bug reports come with their files", async () => {
  const report = { kind: "bug", title: "Écran noir", descriptionHtml: "<p>Au lancement</p>", hydraVersion: "5.0.2", systemInfo: { os: "windows" }, logsSize: 4, attachments: [{ contentType: "image/png", size: 3 }] };
  const answer = await ok(bob, "POST", "/feedback", report);
  assert.equal(answer.attachmentUploads.length, 1);
  assert.equal((await fetch(answer.logsUpload.url, { method: "PUT", body: "logs", headers: answer.logsUpload.headers })).status, 200);
  assert.equal((await fetch(answer.attachmentUploads[0].url, { method: "PUT", body: "png", headers: answer.attachmentUploads[0].headers })).status, 200);
  assert.deepEqual(await ok(null, "POST", "/feedback", report), { logsUpload: null, attachmentUploads: [] });
  assert.equal((await call(bob, "POST", "/feedback", { ...report, title: "x".repeat(70_000) })).status, 413);
  await ok(bob, "POST", `/users/${ana.id}/report`, { reason: "spam", description: "Trop de messages" });

  const desk = await inbox("owner");
  const page = await desk.get("/inbox/reports");
  assert.match(page, /Écran noir/);
  assert.match(page, /Au lancement/);
  assert.match(page, /Trop de messages/);
  const logs = /href="([^"]*journaux[^"]*)"/.exec(page)![1]!.replace(/&#(\d+);/g, (_, code) => String.fromCharCode(Number(code)));
  assert.equal(await (await fetch(base + logs)).text(), "logs");
  const id = db.get("SELECT id FROM feedback WHERE kind = 'feedback' AND user_id = ?", bob.id)!.id;
  await desk.post(`/inbox/reports/${id}`, new URLSearchParams({ done: "1" }));
  assert.equal(db.get("SELECT done FROM feedback WHERE id = ?", id)!.done, 1);
  assert.match((await desk.post(`/inbox/reports/${id}`, new URLSearchParams({ write: "1" }))).headers.get("location")!, /^\/inbox\/\d+$/);
});
