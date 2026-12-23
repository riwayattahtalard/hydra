// The server's own web pages (accounts, support inbox), in Marelle's look.

import { randomBytes } from "node:crypto";
import { HANDLED, type Ctx } from "./http.ts";

export const escape = (text: string) => text.replace(/[&<>"']/g, (char) => `&#${char.charCodeAt(0)};`);
export const localeOf = (ctx: Ctx) =>
  (ctx.query.get("lng") ?? String(ctx.req.headers["accept-language"] ?? "")).toLowerCase().startsWith("fr") ? "fr" : "en";

const STYLE = `
:root{color-scheme:dark}*{box-sizing:border-box}
body{margin:0;min-height:100vh;display:grid;place-items:center;padding:24px;background:#1b1120;color:#f6effa;font:16px/1.5 Onest,"Segoe UI",system-ui,sans-serif}
main{width:100%;max-width:400px;background:#281a2e;border-radius:14px;padding:28px}
.mark{display:flex;gap:6px;margin-bottom:20px}.mark i{width:18px;height:18px;border-radius:5px;background:#4a3553}.mark i:last-child{background:#e8f15b;border-radius:9px 9px 5px 5px}
h1{font:700 26px/1.2 Gabarito,"Segoe UI",system-ui,sans-serif;margin:0 0 20px;text-wrap:balance}
label{display:block;margin:0 0 14px;font-size:14px;color:#cdbdd5}
input{display:block;width:100%;margin-top:6px;padding:11px 12px;border:1px solid #58425f;border-radius:11px;background:#1b1120;color:#f6effa;font:inherit}
input:focus-visible,textarea:focus-visible,button:focus-visible,a:focus-visible{outline:2px solid #e8f15b;outline-offset:2px}
button,.button{display:block;width:100%;margin-top:20px;padding:12px;border:0;border-radius:11px;background:#e8f15b;color:#1b1120;font:600 16px/1.4 inherit;font-family:inherit;text-align:center;text-decoration:none;cursor:pointer}
p{margin:16px 0 0;color:#cdbdd5;font-size:14px}p a{color:#e8f15b}.error{margin:0 0 16px;color:#ffa08f}`;

interface Options {
  status?: number;
  /** An address the page goes to by itself (back to the app). */
  goTo?: string;
  style?: string;
  script?: string;
}

export function page(ctx: Ctx, locale: string, title: string, body: string, { status = 200, goTo, style = "", script = "" }: Options = {}) {
  const nonce = randomBytes(16).toString("base64");
  const code = goTo ? `location.href=${JSON.stringify(goTo).replace(/</g, "\\u003c")}` : script;
  const html = `<!doctype html><html lang="${locale}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${escape(title)} · Marelle</title><style nonce="${nonce}">${STYLE}${style}</style></head><body><main><div class="mark" aria-hidden="true"><i></i><i></i><i></i></div><h1>${escape(title)}</h1>${body}</main>${code ? `<script nonce="${nonce}">${code}</script>` : ""}</body></html>`;
  ctx.res.writeHead(status, {
    "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store", "Referrer-Policy": "same-origin",
    "X-Frame-Options": "DENY", "X-Content-Type-Options": "nosniff",
    "Content-Security-Policy": `default-src 'none'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; img-src 'self'; media-src 'self'; connect-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'`,
  }).end(html);
  return HANDLED;
}

export function redirect(ctx: Ctx, to: string) {
  ctx.res.writeHead(303, { Location: to, "Cache-Control": "no-store" }).end();
  return HANDLED;
}
