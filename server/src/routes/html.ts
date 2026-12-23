/** Keeps the formatting of the app's editor and drops everything else: no attributes, no unknown tags. */
export function sanitizeHtml(html: string): string {
  const allowed = new Set(["p", "br", "b", "strong", "i", "em", "u", "s", "strike", "ul", "ol", "li", "blockquote", "code", "pre", "h1", "h2", "h3", "h4", "div", "span"]);
  const text = html.replace(/<!--[\s\S]*?-->/g, "").replace(/<(script|style|iframe|object|svg|math|template)\b[\s\S]*?(<\/\1\s*>|$)/gi, "");
  let out = "";
  let at = 0;
  const plain = (part: string) => part.replace(/</g, "&lt;").replace(/>/g, "&gt;");
  for (const found of text.matchAll(/<(\/?)([a-z][a-z0-9]*)\b[^<>]*>/gi)) {
    out += plain(text.slice(at, found.index));
    const tag = found[2]!.toLowerCase();
    if (allowed.has(tag)) out += `<${found[1]}${tag}>`;
    at = found.index + found[0].length;
  }
  return out + plain(text.slice(at));
}
export const plainText = (html: string) => html.replace(/<[^>]*>/g, " ").replace(/&nbsp;/g, " ").trim();
