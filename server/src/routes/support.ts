// The app's side of support: the calls of Chatwoot's website widget
// (`hydra-core/src/support.rs`), under /support.

import { requireUser, safeEqual, signature } from "../auth.ts";
import { db, type Row } from "../db.ts";
import { publicImage } from "../files.ts";
import { ApiError, rateLimit, route, str, type Ctx } from "../http.ts";
import { findUser } from "../people.ts";
import {
  addMessage, agents, conversation, ensureThread, hasMessages, makeToken, message, openToken, setStatus, teamOnline, tellRoom, threadOf, USER, userTyping,
  type StoredFile,
} from "../support.ts";
import { parseJson } from "../util.ts";
import { readForm, storeFormFiles } from "../upload.ts";

const WIDGET = "/support/api/v1/widget";
const TOKEN_DAYS = 180;

/** Who the app signs in to support as: signed, so nobody takes another's place. */
const identityHash = (userId: string) => signature("support-identity", userId);
route("GET", "/profile/support-identity", (ctx) => {
  const userId = requireUser(ctx);
  return { identifier: userId, identifierHash: identityHash(userId) };
});

const visitor = (ctx: Ctx) => openToken("support", String(ctx.req.headers["x-auth-token"] ?? ""));
function contact(ctx: Ctx): string {
  const userId = visitor(ctx);
  if (!userId) throw new ApiError(401, "support/unauthorized");
  return userId;
}

route("POST", `${WIDGET}/config`, (ctx) => {
  const given = String(ctx.req.headers["x-auth-token"] ?? "");
  const userId = visitor(ctx);
  // A stranger's token opens nothing: only `set_user` gives a real one
  if (given && given !== "nobody" && !userId) throw new ApiError(401, "support/unauthorized");
  return {
    website_channel_config: {
      auth_token: userId ? given : "nobody", enabled_features: ["end_conversation", "attachments"], allow_messages_after_resolved: true,
      reply_time: "in_a_day", working_hours_enabled: false, working_hours: [], utc_off_set: "+00:00",
    },
    contact: { pubsub_token: userId ? makeToken("support-room", userId, 0) : "" },
  };
});
route("PATCH", `${WIDGET}/contact/set_user`, async (ctx) => {
  rateLimit(`support-user:${ctx.ip}`, 60, 60_000);
  const body = await ctx.json();
  const userId = str(body.identifier, "support/bad-identity", 20);
  if (!safeEqual(String(body.identifier_hash ?? ""), identityHash(userId)) || !findUser(userId)) throw new ApiError(401, "support/bad-identity");
  const { language, version } = body.custom_attributes ?? {};
  about(ensureThread(userId), { language, version });
  return visitor(ctx) === userId ? { id: userId } : { id: userId, widget_auth_token: makeToken("support", userId, TOKEN_DAYS) };
});

/** What the team sees about the user: version, language, screen. */
function about(thread: Row, values: Record<string, unknown>) {
  const kept = parseJson<Record<string, string>>(thread.about, {});
  for (const [key, value] of Object.entries(values).slice(0, 20)) {
    if (/^[a-z_]{1,40}$/.test(key) && typeof value === "string") kept[key] = value.slice(0, 300);
  }
  db.run("UPDATE support_threads SET about = ? WHERE id = ?", JSON.stringify(kept), thread.id);
}

route("GET", `${WIDGET}/inbox_members`, (ctx) => {
  contact(ctx);
  return {
    payload: agents().map((agent) => ({
      id: agent.id, name: agent.name, avatar_url: publicImage(ctx.base, agent.picture) ?? "", availability_status: teamOnline(agent.userId) ? "online" : "offline",
    })),
  };
});

const CONVERSATIONS = `${WIDGET}/conversations`;
route("GET", CONVERSATIONS, (ctx) => {
  const thread = threadOf(contact(ctx));
  return thread && hasMessages(thread) ? conversation(thread) : {};
});
route("POST", CONVERSATIONS, async (ctx) => {
  const sent = await receive(ctx);
  return { ...conversation(threadOf(contact(ctx))!), messages: [sent] };
});
route("POST", `${CONVERSATIONS}/set_custom_attributes`, async (ctx) => {
  about(ensureThread(contact(ctx)), (await ctx.json()).custom_attributes ?? {});
  return {};
});
route("POST", `${CONVERSATIONS}/toggle_typing`, async (ctx) => {
  userTyping(contact(ctx), (await ctx.json()).typing_status === "on");
  return {};
});
route("POST", `${CONVERSATIONS}/update_last_seen`, (ctx) => {
  db.run("UPDATE support_threads SET user_seen_at = ? WHERE user_id = ?", Math.floor(Date.now() / 1000), contact(ctx));
  return {};
});
route("GET", `${CONVERSATIONS}/toggle_status`, (ctx) => {
  const thread = threadOf(contact(ctx));
  if (!hasMessages(thread)) throw new ApiError(404, "support/no-conversation");
  setStatus(ctx.base, thread!, "resolved");
  return {};
});

const MESSAGES = `${WIDGET}/messages`;
route("GET", MESSAGES, (ctx) => {
  const thread = threadOf(contact(ctx));
  const before = Number(ctx.query.get("before")) || Number.MAX_SAFE_INTEGER;
  const after = ctx.query.get("after");
  const rows = !thread ? []
    : after !== null
      ? db.all("SELECT * FROM support_messages WHERE thread_id = ? AND id > ? AND id < ? ORDER BY id LIMIT 100", thread.id, Number(after) || 0, before)
      : db.all("SELECT * FROM support_messages WHERE thread_id = ? AND id < ? ORDER BY id DESC LIMIT 20", thread.id, before).reverse();
  return { payload: rows.map((row) => message(ctx.base, row)), meta: { contact_last_seen_at: thread?.user_seen_at ?? 0 } };
});

async function receive(ctx: Ctx) {
  const userId = contact(ctx);
  rateLimit(`support:${userId}`, 20, 60_000);
  let content: unknown;
  let reply: unknown;
  let files: StoredFile[] = [];
  if (String(ctx.req.headers["content-type"] ?? "").startsWith("multipart/")) {
    const form = await readForm(ctx);
    content = form.get("message[content]") ?? "";
    reply = form.get("message[reply_to]");
    files = await storeFormFiles(userId, form, "message[attachments][]");
  } else {
    const { message: given } = await ctx.json();
    content = given?.content;
    reply = given?.reply_to;
  }
  const text = str(content, "support/bad-message", 20_000, files.length ? 0 : 1);
  const thread = ensureThread(userId);
  const answered = db.get("SELECT id FROM support_messages WHERE thread_id = ? AND id = ?", thread.id, Number(reply) || 0);
  userTyping(userId, false);
  return addMessage(ctx.base, thread, { type: USER, authorId: userId, content: text, files, attributes: answered ? { in_reply_to: answered.id } : {} });
}
route("POST", MESSAGES, receive);
route("PATCH", `${MESSAGES}/:id`, async (ctx) => {
  const thread = threadOf(contact(ctx));
  const row = thread && db.get("SELECT * FROM support_messages WHERE id = ? AND thread_id = ? AND content_type = 'input_csat'", Number(ctx.params.id), thread.id);
  if (!row) throw new ApiError(404, "support/message-not-found");
  const given = (await ctx.json()).message?.submitted_values?.csat_survey_response ?? {};
  if (![1, 2, 3, 4, 5].includes(given.rating)) throw new ApiError(400, "support/bad-rating");
  const attributes = {
    ...parseJson<Row>(row.attributes, {}),
    submitted_values: { csat_survey_response: { rating: given.rating, feedback_message: String(given.feedback_message ?? "").slice(0, 2000) } },
  };
  db.run("UPDATE support_messages SET attributes = ? WHERE id = ?", JSON.stringify(attributes), row.id);
  const out = message(ctx.base, { ...row, attributes: JSON.stringify(attributes) });
  tellRoom(thread!.user_id, "message.updated", out);
  return out;
});

// The app sorts conversations with labels ("subscriber"…): nothing to sort here
route("POST", `${WIDGET}/labels`, (ctx) => (contact(ctx), {}));
route("DELETE", `${WIDGET}/labels/:label`, (ctx) => (contact(ctx), {}));
