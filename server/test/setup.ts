// A server on a free port, with a few games.

import "./env.ts";
import type { AddressInfo } from "node:net";
import { after } from "node:test";
import { signUp, startSession } from "../src/auth.ts";
import { keep, saveGames } from "../src/catalogue/games.ts";
import { catalogue, db } from "../src/db.ts";
import { createServer } from "../src/server.ts";

export { catalogue, db };

const server = createServer();
await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
export const base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
after(() => {
  server.close();
  server.closeAllConnections();
  db.raw.close();
  catalogue.raw.close();
});

saveGames(
  [
    { shop: "steam", objectId: "400", title: "Portal", popularity: 1000, rating: 98, achievements: true, deck: 3, genres: ["Action"], tags: [19, 1664], developers: ["Valve"], released: 1191974400, assets: { icon: "abc", header: "header.jpg" } },
    { shop: "steam", objectId: "620", title: "Portal 2", popularity: 2000, rating: 97, achievements: true, deck: 2, genres: ["Action", "Adventure"], tags: [19, 21, 1664], developers: ["Valve"], released: 1303171200 },
    { shop: "steam", objectId: "10", title: "Counter-Strike", popularity: 1500, rating: 90, genres: ["Action"], tags: [19], released: 973123200 },
    { shop: "steam", objectId: "99", title: "Portal After Dark", popularity: 9000, adult: true },
    { shop: "launchbox", objectId: "7", title: "Kingdom Hearts", platform: "Sony Playstation 2", popularity: 50, genres: ["Role-Playing"], screenshots: ["a.png"], assets: { cover: "c.png" } },
    { shop: "launchbox", objectId: "8", title: "007: Agent Under Fire", platform: "Nintendo GameCube", popularity: 5 },
  ],
  1,
);
const gameId = (objectId: string) => catalogue.get("SELECT id FROM games WHERE object_id = ?", objectId)!.id;
catalogue.run("INSERT INTO roms VALUES ('serial', 'SLUS20370', 'Sony Playstation 2', 'SLUS-20370', ?), ('serial', 'GW7E', 'Nintendo GameCube', 'DL-DOL-GW7E-USA', ?), ('crc', 'D445F698', 'x', 'D445F698', ?)", gameId("7"), gameId("8"), gameId("7"));
catalogue.run("INSERT INTO executables VALUES ('400', 'win32', 'hl2.exe'), ('10', 'win32', 'hl2.exe'), ('620', 'win32', 'portal2.exe')");
for (const id of ["400", "620"]) {
  keep(`achievements:${id}:en`, [
    { name: "FIRST", displayName: "First", description: "Do it", icon: "i", icongray: "g", hidden: false, globalUnlockPercentage: 50, points: 10 },
    { name: "RARE", displayName: "Rare", description: "", icon: "i", icongray: "g", hidden: true, globalUnlockPercentage: 1, points: 80 },
  ]);
  keep(`points:${id}`, { FIRST: 10, RARE: 80 });
}
keep("points:10", {});

export interface Account { id: string; token: string; refresh: string; name: string }

const form = (path: string, values: Record<string, string>) =>
  fetch(`${base}/account${path}`, { method: "POST", body: new URLSearchParams(values), headers: { "Accept-Language": "en" } });
export { form };

export function readAuth(html: string) {
  const payload = /hydralauncher:\/\/auth\?payload=([^"&]+)/.exec(html)?.[1];
  if (!payload) throw new Error(`no payload in ${html.slice(0, 2000)}`);
  return JSON.parse(Buffer.from(decodeURIComponent(payload), "base64").toString("utf8"));
}
// Straight through the code, so the sign-up limit doesn't count the tests
export async function account(name: string): Promise<Account> {
  const id = await signUp({ username: name, email: "", password: "correct horse" });
  const session = startSession(id);
  return { id, name, token: session.accessToken, refresh: session.refreshToken };
}

export async function call(who: Account | null, method: string, path: string, body?: unknown) {
  const response = await fetch(base + path, {
    method,
    headers: { "Content-Type": "application/json", ...(who ? { Authorization: `Bearer ${who.token}` } : {}) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  return { status: response.status, body: text ? JSON.parse(text) : null };
}
/** The body of a call that must succeed. */
export async function ok(who: Account | null, method: string, path: string, body?: unknown) {
  const answer = await call(who, method, path, body);
  if (answer.status >= 300) throw new Error(`${method} ${path}: ${answer.status} ${JSON.stringify(answer.body)}`);
  return answer.body;
}
