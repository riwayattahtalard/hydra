// The support inbox, for the server's admins: a web page to read and answer
// conversations, bug reports and reported people. `npm run cli -- admin <name>`.

import { signIn } from "../auth.ts";
import { db, type Row } from "../db.ts";
import { fileUrl } from "../files.ts";
import { ApiError, HANDLED, rateLimit, route, type Ctx } from "../http.ts";
import { escape, localeOf, page, redirect } from "../page.ts";
import { findUser } from "../people.ts";
import {
  addMessage, ensureThread, isAdmin, isTyping, makeToken, openToken, setStatus, TEAM, TEMPLATE, teamHere, tellRoom, USER, type StoredFile,
} from "../support.ts";
import { parseJson } from "../util.ts";
import { readForm, storeFormFiles } from "../upload.ts";
import { reported } from "../reported.ts";
import { plainText } from "./html.ts";

const TEXTS = {
  fr: {
    inbox: "Support", signIn: "Se connecter", login: "Pseudo ou e-mail", password: "Mot de passe", signOut: "Se déconnecter",
    messages: "Messages", reports: "Rapports", none: "Aucun message pour l'instant.", noReports: "Aucun rapport pour l'instant.",
    notAdmin: "Ce compte n'a pas accès à la boîte de réception.", wrong: "Pseudo ou mot de passe incorrect.", tooMany: "Trop d'essais. Réessayez dans quelques minutes.",
    solved: "Résolu", solve: "Marquer comme résolu", reopen: "Rouvrir", answer: "Votre réponse", send: "Envoyer", files: "Joindre des fichiers",
    typing: "écrit…", rating: "Note donnée", askedRating: "Une note a été demandée.", you: "Support", newBadge: "Nouveau", back: "Tous les messages",
    bug: "Bug", feature: "Idée", other: "Autre", person: "Personne signalée", chat: "Message signalé", content: "Contenu signalé", done: "Marquer comme traité",
    undo: "Remettre à traiter", write: "Lui écrire", guest: "Quelqu'un sans compte", details: "Détails", empty: "Écrivez un message ou joignez un fichier.",
    failed: "L'envoi a échoué. Vérifiez la taille des fichiers (40 Mo chacun, 80 Mo en tout) puis réessayez.", file: "Fichier", picture: "Image", remove: "Supprimer ce contenu", gone: "Ce contenu n'existe plus.",
  },
  en: {
    inbox: "Support", signIn: "Sign in", login: "Username or email", password: "Password", signOut: "Sign out",
    messages: "Messages", reports: "Reports", none: "No messages yet.", noReports: "No reports yet.",
    notAdmin: "This account can't open the inbox.", wrong: "Wrong username or password.", tooMany: "Too many tries. Try again in a few minutes.",
    solved: "Solved", solve: "Mark as solved", reopen: "Reopen", answer: "Your answer", send: "Send", files: "Attach files",
    typing: "is typing…", rating: "Rating", askedRating: "A rating was asked for.", you: "Support", newBadge: "New", back: "All messages",
    bug: "Bug", feature: "Idea", other: "Other", person: "Reported person", chat: "Reported message", content: "Reported content", done: "Mark as handled",
    undo: "Put back", write: "Write to them", guest: "Someone without an account", details: "Details", empty: "Write a message or attach a file.",
    failed: "Not sent. Check the size of the files (40 MB each, 80 MB in all), then try again.", file: "File", picture: "Picture", remove: "Delete this content", gone: "This content is gone.",
  },
};
type Texts = (typeof TEXTS)["fr"];

const STYLE = `
body{place-items:start center}main{max-width:820px}
nav{display:flex;flex-wrap:wrap;gap:8px;margin:0 0 20px}nav a,nav button{width:auto;margin:0;padding:8px 14px;border-radius:11px;background:#38253f;color:#f6effa;text-decoration:none;font-size:15px;font-weight:500}
nav a[aria-current]{background:#e8f15b;color:#1b1120;font-weight:600}nav form{margin-left:auto}
.card{display:block;margin:0 0 10px;padding:14px 16px;border-radius:14px;background:#38253f;color:inherit;text-decoration:none}a.card:hover{background:#432d4b}
.card b{font-weight:600}.row{display:flex;flex-wrap:wrap;gap:4px 12px;align-items:baseline;justify-content:space-between}.row small,.meta{color:#cdbdd5;font-size:13px}
.text{margin:4px 0 0;color:inherit;font-size:15px;white-space:pre-wrap;overflow-wrap:anywhere}.cut{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;color:#cdbdd5}
.tag{padding:2px 9px;border-radius:7px;background:#e8f15b;color:#1b1120;font-size:13px;font-weight:600}.tag.quiet{background:#4a3553;color:#f6effa}
.log{display:flex;flex-direction:column;gap:10px;margin:0 0 20px}.bubble{max-width:85%;padding:10px 14px;border-radius:14px;background:#38253f}.bubble.team{align-self:flex-end;background:#4a3553}.line{align-self:center;color:#cdbdd5;font-size:14px;margin:0;text-align:center}
.bubble a,.card a{color:#e8f15b}.bubble img,.card img{display:block;max-width:100%;max-height:320px;margin-top:8px;border-radius:11px}
textarea{display:block;width:100%;min-height:96px;margin-top:6px;padding:11px 12px;border:1px solid #58425f;border-radius:11px;background:#1b1120;color:#f6effa;font:inherit;resize:vertical}
.actions{display:flex;flex-wrap:wrap;gap:10px;align-items:center}.actions button,.actions .button{width:auto;margin:0;padding:10px 18px}.quiet{background:#4a3553;color:#f6effa}
details{margin-top:8px;font-size:14px;color:#cdbdd5}details pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:13px}`;

/** Keeps the page's list fresh, and tells the user when the team is typing. */
const SCRIPT = `
const live=document.getElementById("live"),url=new URL(location.href);url.searchParams.set("part","1");
let shown=null;
setInterval(async()=>{try{const r=await fetch(url);if(!r.ok)return;const h=await r.text();if(shown===null||h===shown){shown=h;return}shown=h;live.innerHTML=h;if(document.querySelector(".log"))scrollTo(0,document.body.scrollHeight)}catch{}},4000);
const box=document.querySelector("textarea");let told=0;
if(box){scrollTo(0,document.body.scrollHeight);box.addEventListener("input",()=>{if(Date.now()-told>4000){told=Date.now();fetch(location.pathname+"/typing",{method:"POST"}).catch(()=>{})}});
box.addEventListener("keydown",e=>{if(e.key==="Enter"&&(e.ctrlKey||e.metaKey))box.form.requestSubmit()})}`;

const COOKIE = "marelle_inbox";
const DAYS = 30;
const cookie = (ctx: Ctx, value: string, age: number) =>
  ctx.res.setHeader("Set-Cookie", `${COOKIE}=${value}; Path=/inbox; HttpOnly; SameSite=Strict; Max-Age=${age}${ctx.base.startsWith("https:") ? "; Secure" : ""}`);
function admin(ctx: Ctx): string | null {
  const token = new RegExp(`(?:^|; )${COOKIE}=([^;]+)`).exec(String(ctx.req.headers.cookie ?? ""))?.[1] ?? "";
  const userId = openToken("inbox", token);
  return userId && isAdmin(userId) ? userId : null;
}
/** The admin behind a change made from the page itself. */
function acting(ctx: Ctx): string {
  const origin = String(ctx.req.headers.origin ?? "");
  const host = URL.canParse(origin) ? new URL(origin).host : "";
  if (host !== ctx.req.headers.host && host !== new URL(ctx.base).host) throw new ApiError(403, "inbox/bad-origin");
  const userId = admin(ctx);
  if (!userId) throw new ApiError(401, "inbox/signed-out");
  return userId;
}

function signInPage(ctx: Ctx, error?: keyof Texts, status = 200) {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  return page(ctx, locale, texts.inbox, `${error ? `<p class="error" role="alert">${escape(texts[error])}</p>` : ""}<form method="post" action="/inbox/sign-in?lng=${locale}"><label>${texts.login}<input name="login" autocomplete="username" required></label><label>${texts.password}<input name="password" type="password" autocomplete="current-password" required></label><button>${texts.signIn}</button></form>`, { status });
}
route("POST", "/inbox/sign-in", async (ctx) => {
  const form = await readForm(ctx);
  const login = String(form.get("login") ?? "").trim();
  let userId: string;
  try {
    rateLimit(`signin:${ctx.ip}`, 10, 5 * 60_000);
    rateLimit(`signin-user:${login.toLowerCase().slice(0, 200)}`, 20, 15 * 60_000);
    userId = await signIn(login, String(form.get("password") ?? ""));
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    return signInPage(ctx, error.status === 429 ? "tooMany" : "wrong", error.status);
  }
  if (!isAdmin(userId)) return signInPage(ctx, "notAdmin", 403);
  cookie(ctx, makeToken("inbox", userId, DAYS), DAYS * 24 * 60 * 60);
  return redirect(ctx, "/inbox");
});
route("POST", "/inbox/sign-out", (ctx) => {
  cookie(ctx, "", 0);
  return redirect(ctx, "/inbox");
});

// ---- pages

const date = (locale: string, at: number) => new Date(at).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
const size = (bytes: number) => (bytes >= 1024 * 1024 ? `${(bytes / 1024 / 1024).toFixed(1)} MB` : `${Math.ceil(bytes / 1024)} KB`);
const filesHtml = (files: StoredFile[]) =>
  files.map((file) => {
    // Relative: the page may be open under another address of the server
    const url = escape(fileUrl("", file.key, file.name, file.type));
    const picture = /^image\/(png|jpeg|gif|webp)$/.test(file.type);
    return `<a class="text" href="${url}" target="_blank" rel="noopener">${picture ? `<img src="${url}" alt="${escape(file.name)}">` : `${escape(file.name)} (${size(file.size)})`}</a>`;
  }).join("");

/** Without `?part=1` the whole page, with it only what changes over time. */
function show(ctx: Ctx, tab: "messages" | "reports", title: string, live: string, rest = "", status = 200) {
  if (ctx.query.has("part")) {
    ctx.res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff", "Content-Security-Policy": "sandbox; default-src 'none'" }).end(live);
    return HANDLED;
  }
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const reports = db.get("SELECT COUNT(*) AS n FROM feedback WHERE done = 0")!.n;
  const link = (to: string, name: "messages" | "reports", count: number) =>
    `<a href="${to}"${tab === name ? ' aria-current="page"' : ""}>${texts[name]}${count ? ` (${count})` : ""}</a>`;
  const nav = `<nav>${link("/inbox", "messages", 0)}${link("/inbox/reports", "reports", reports)}<form method="post" action="/inbox/sign-out"><button>${texts.signOut}</button></form></nav>`;
  return page(ctx, locale, title, `${nav}<div id="live">${live}</div>${rest}`, { style: STYLE, script: SCRIPT, status });
}

route("GET", "/inbox", (ctx) => {
  const userId = admin(ctx);
  if (!userId) return signInPage(ctx);
  teamHere(userId);
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const threads = db.all(
    `SELECT t.*, m.content, m.files, m.created_at, u.display_name, u.username,
       (SELECT COUNT(*) FROM support_messages n WHERE n.thread_id = t.id AND n.type = 0 AND n.id > t.team_seen_id) AS unread
     FROM support_threads t JOIN users u ON u.id = t.user_id
     JOIN support_messages m ON m.id = (SELECT MAX(id) FROM support_messages WHERE thread_id = t.id AND type <> ${TEMPLATE})
     ORDER BY t.status = 'resolved', m.id DESC LIMIT 200`,
  );
  const live = threads.map((row) =>
    `<a class="card" href="/inbox/${row.id}"><span class="row"><b>${escape(row.display_name)}</b><small>${row.unread ? `<span class="tag">${texts.newBadge}</span> ` : ""}${row.status === "resolved" ? `<span class="tag quiet">${texts.solved}</span> ` : ""}${date(locale, row.created_at * 1000)}</small></span><span class="text cut">${escape(row.content || parseJson<StoredFile[]>(row.files, []).map((file) => file.name).join(", "))}</span></a>`,
  ).join("") || `<p>${texts.none}</p>`;
  return show(ctx, "messages", texts.inbox, live);
});

const thread = (ctx: Ctx) => {
  const row = db.get("SELECT * FROM support_threads WHERE id = ?", Number(ctx.params.id) || 0);
  if (!row) throw new ApiError(404, "inbox/not-found");
  return row;
};

function threadPage(ctx: Ctx, row: Row, error?: string, draft = "") {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const user = findUser(row.user_id)!;
  const lines = db.all("SELECT * FROM (SELECT * FROM support_messages WHERE thread_id = ? ORDER BY id DESC LIMIT 300) ORDER BY id", row.id).map((entry) => {
    if (entry.type === TEMPLATE) {
      const given = parseJson<Row>(entry.attributes, {}).submitted_values?.csat_survey_response;
      return `<p class="line">${given ? `${texts.rating} : ${given.rating}/5${given.feedback_message ? ` (${escape(given.feedback_message)})` : ""}` : texts.askedRating}</p>`;
    }
    const who = entry.type === USER ? user.display_name : (findUser(entry.author_id)?.display_name ?? texts.you);
    return `<div class="bubble${entry.type === TEAM ? " team" : ""}"><span class="meta">${escape(who)}, ${date(locale, entry.created_at * 1000)}</span>${entry.content ? `<p class="text">${escape(entry.content)}</p>` : ""}${filesHtml(parseJson(entry.files, []))}</div>`;
  });
  const about = Object.entries(parseJson<Record<string, string>>(row.about, {})).map(([key, value]) => `${key}: ${value}`).join(" · ");
  const live = `<div class="log">${lines.join("")}${isTyping(user.id) ? `<p class="line">${escape(user.display_name)} ${texts.typing}</p>` : ""}</div>`;
  const solved = row.status === "resolved";
  const rest = `${error ? `<p class="error" role="alert">${escape(error)}</p>` : ""}<form method="post" enctype="multipart/form-data" action="/inbox/${row.id}"><label>${texts.answer}<textarea name="text">${escape(draft)}</textarea></label><label>${texts.files}<input type="file" name="files" multiple></label><div class="actions"><button>${texts.send}</button></div></form>
<form method="post" action="/inbox/${row.id}/status"><input type="hidden" name="status" value="${solved ? "open" : "resolved"}"><p class="actions"><button class="quiet">${solved ? texts.reopen : texts.solve}</button><span class="meta">@${escape(user.username)}${about ? ` · ${escape(about)}` : ""}</span></p></form>`;
  return show(ctx, "messages", user.display_name, live, rest, error ? 400 : 200);
}

route("GET", "/inbox/:id", (ctx) => {
  const userId = admin(ctx);
  if (!userId) return ctx.query.has("part") ? redirect(ctx, "/inbox") : signInPage(ctx);
  teamHere(userId);
  if (ctx.params.id === "reports") return reportsPage(ctx);
  const row = thread(ctx);
  db.run("UPDATE support_threads SET team_seen_id = (SELECT COALESCE(MAX(id), 0) FROM support_messages WHERE thread_id = ?) WHERE id = ?", row.id, row.id);
  return threadPage(ctx, row);
});
route("POST", "/inbox/:id", async (ctx) => {
  const userId = acting(ctx);
  const row = thread(ctx);
  const texts = TEXTS[localeOf(ctx)];
  let text = "";
  try {
    const form = await readForm(ctx);
    text = String(form.get("text") ?? "").trim().slice(0, 20_000);
    const files = await storeFormFiles(userId, form, "files");
    if (!text && files.length === 0) return threadPage(ctx, row, texts.empty);
    tellRoom(row.user_id, "conversation.typing_off", {});
    addMessage(ctx.base, row, { type: TEAM, authorId: userId, content: text, files });
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    return threadPage(ctx, row, texts.failed, text);
  }
  return redirect(ctx, `/inbox/${row.id}`);
});
route("POST", "/inbox/:id/status", async (ctx) => {
  acting(ctx);
  const row = thread(ctx);
  setStatus(ctx.base, row, (await readForm(ctx)).get("status") === "open" ? "open" : "resolved");
  return redirect(ctx, `/inbox/${row.id}`);
});
route("POST", "/inbox/:id/typing", (ctx) => {
  const user = findUser(acting(ctx))!;
  const row = thread(ctx);
  tellRoom(row.user_id, "conversation.typing_on", { user: { name: user.display_name } });
  return {};
});

// ---- bug reports, ideas, and what people report about each other

function reportsPage(ctx: Ctx) {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const live = db.all("SELECT * FROM feedback ORDER BY done, created_at DESC LIMIT 200").map((row) => {
    const body = parseJson<Row>(row.body, {});
    const kind = row.kind === "feedback" ? (texts[body.kind as "bug" | "feature" | "other"] ?? texts.other)
      : row.kind.startsWith("report user") ? texts.person : row.kind.startsWith("report message") ? texts.chat : texts.content;
    const from = row.user_id ? findUser(row.user_id) : undefined;
    const content = /^report (?!user)/.test(row.kind) ? reported(row.kind, row.user_id) : undefined;
    const target = content?.author ?? /^report user (\S+)$/.exec(row.kind)?.[1];
    const shown = content ? `${filesHtml(content.files)}${content.text ? `<p class="text">« ${escape(plainText(content.text))} »</p>` : ""}` : content === null ? `<p class="text">${texts.gone}</p>` : "";
    const words = body.descriptionHtml ? plainText(String(body.descriptionHtml).replace(/<\/(p|li|div)>|<br\s*\/?>/gi, "\n")) : String(body.description ?? body.reason ?? "");
    const { descriptionHtml: _, title, kind: __, ...more } = body;
    return `<div class="card"><span class="row"><b><span class="tag${row.done ? " quiet" : ""}">${kind}</span> ${escape(String(title ?? (target ? (findUser(target)?.display_name ?? target) : "")))}</b><small>${escape(from?.display_name ?? texts.guest)}, ${date(locale, Date.parse(row.created_at))}</small></span>${words ? `<p class="text">${escape(words)}</p>` : ""}${filesHtml(parseJson(row.files, []))}${shown}
<details><summary>${texts.details}</summary><pre>${escape(`${row.kind}\n${JSON.stringify(more, null, 2)}`)}</pre></details>
<form method="post" action="/inbox/reports/${row.id}"><p class="actions"><button class="quiet" name="done" value="${row.done ? 0 : 1}">${row.done ? texts.undo : texts.done}</button>${content?.remove ? `<button class="quiet" name="remove" value="1">${texts.remove}</button>` : ""}${from ? `<button class="quiet" name="write" value="1">${texts.write}</button>` : ""}</p></form></div>`;
  }).join("") || `<p>${texts.noReports}</p>`;
  return show(ctx, "reports", texts.reports, live);
}
route("POST", "/inbox/reports/:report", async (ctx) => {
  acting(ctx);
  const row = db.get("SELECT * FROM feedback WHERE id = ?", ctx.params.report);
  if (!row) throw new ApiError(404, "inbox/not-found");
  const form = await readForm(ctx);
  if (form.has("write") && row.user_id && findUser(row.user_id)) return redirect(ctx, `/inbox/${ensureThread(row.user_id).id}`);
  if (form.has("remove")) await reported(row.kind, row.user_id)?.remove?.();
  db.run("UPDATE feedback SET done = ? WHERE id = ?", form.has("remove") || form.get("done") === "1" ? 1 : 0, row.id);
  return redirect(ctx, "/inbox/reports");
});
