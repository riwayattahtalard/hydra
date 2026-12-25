// The Steam account of a user: signing in at Steam (OpenID), then the library
// and achievements the app reads and sends.

import { requireUser } from "../auth.ts";
import { config } from "../config.ts";
import type { Row } from "../db.ts";
import { ApiError, HANDLED, rateLimit, route, str, type Ctx } from "../http.ts";
import {
  cancelRun, finishRun, forgetImports, importGames, keepPart, latestRun, link, linkOf, pastDate, pendingRun, secondsOf, startRun, unlink, type ImportedGame,
} from "../imports.ts";
import { makeToken, openToken } from "../support.ts";
import { db } from "../db.ts";
import { logError } from "../util.ts";

const PATH = "/profile/integrations/steam";
const OPENID = "https://steamcommunity.com/openid/login";
const APP = "hydralauncher://steam-connected";
const RETURN = "/profile/oauth/steam/return";

route("GET", "/profile/oauth/steam/start", (ctx) => {
  const userId = requireUser(ctx);
  rateLimit(`steam-link:${userId}`, 20, 60 * 60_000);
  const back = `${ctx.base}${RETURN}?state=${encodeURIComponent(makeToken("steam-link", userId, 1 / 24))}`;
  return {
    authorizationUrl: `${OPENID}?${new URLSearchParams({
      "openid.ns": "http://specs.openid.net/auth/2.0", "openid.mode": "checkid_setup", "openid.return_to": back, "openid.realm": ctx.base,
      "openid.identity": "http://specs.openid.net/auth/2.0/identifier_select", "openid.claimed_id": "http://specs.openid.net/auth/2.0/identifier_select",
    })}`,
  };
});

/** The SteamID64 Steam vouches for, or an error. */
async function steamIdOf(ctx: Ctx): Promise<string> {
  const given = (name: string) => ctx.query.get(`openid.${name}`) ?? "";
  const id = /^https?:\/\/steamcommunity\.com\/openid\/id\/(\d{17})$/.exec(given("claimed_id"))?.[1];
  const signed = given("signed").split(",");
  const ours = given("return_to").startsWith(`${ctx.base}${RETURN}?`) && new URL(given("return_to")).searchParams.get("state") === ctx.query.get("state");
  if (given("mode") !== "id_res" || !id || given("op_endpoint") !== OPENID || !ours || !["claimed_id", "return_to", "response_nonce"].every((name) => signed.includes(name))) {
    throw new ApiError(400, "steam-openid-invalid");
  }
  const form = new URLSearchParams([...ctx.query].filter(([name]) => name.startsWith("openid.")));
  form.set("openid.mode", "check_authentication");
  const answer = await fetch(OPENID, { method: "POST", body: form, signal: AbortSignal.timeout(20_000) });
  if (!answer.ok || !/^is_valid:true$/m.test(await answer.text())) throw new ApiError(400, "steam-openid-invalid");
  return id;
}
/** The name and picture of the public profile page. */
async function profileOf(id: string) {
  try {
    const answer = await fetch(`https://steamcommunity.com/profiles/${id}/?xml=1`, { signal: AbortSignal.timeout(15_000) });
    const text = await answer.text();
    const read = (tag: string) => new RegExp(`<${tag}>\\s*(?:<!\\[CDATA\\[)?([\\s\\S]*?)(?:\\]\\]>)?\\s*</${tag}>`).exec(text)?.[1]?.trim();
    const picture = read("avatarFull");
    return { name: (read("steamID") || id).slice(0, 100), picture: picture && /^https:\/\//.test(picture) ? picture : null };
  } catch (error) {
    logError("Steam profile", error);
    return { name: id, picture: null };
  }
}
async function linkSteam(userId: string, id: string) {
  const profile = await profileOf(id);
  // Another Steam account: the first one's games don't stay
  if (linkOf(userId, "steam") && linkOf(userId, "steam")!.account_id !== id) forgetImports(userId, "steam");
  link(userId, "steam", { id, ...profile });
}
route("GET", RETURN, async (ctx) => {
  let error = "";
  try {
    const userId = openToken("steam-link", ctx.query.get("state") ?? "");
    if (!userId) throw new ApiError(400, "steam-openid-expired");
    const id = await steamIdOf(ctx);
    await linkSteam(userId, id);
  } catch (caught) {
    error = caught instanceof ApiError ? caught.code : "steam-openid-failed";
    if (!(caught instanceof ApiError)) logError("Steam sign-in", caught);
  }
  ctx.res.writeHead(302, { Location: error ? `${APP}?error=${encodeURIComponent(error)}` : APP, "Cache-Control": "no-store" }).end();
  return HANDLED;
});
/** Steam sometimes refuses its own sign-in, to every site. The app then names
 *  the account its Steam window is signed in to. Only for this PC's server: one
 *  that others use wants Steam's word. */
route("POST", "/profile/oauth/steam/session", async (ctx) => {
  const userId = requireUser(ctx);
  if (!config.local) throw new ApiError(403, "steam-openid-required");
  rateLimit(`steam-link:${userId}`, 20, 60 * 60_000);
  const id = str((await ctx.json()).steamId64, "steam-id-invalid", 17);
  if (!/^\d{17}$/.test(id)) throw new ApiError(400, "steam-id-invalid");
  await linkSteam(userId, id);
  return {};
});
route("DELETE", "/profile/oauth/steam", (ctx) => {
  const userId = requireUser(ctx);
  if (ctx.query.get("deleteImportedData") === "false" && linkOf(userId, "steam")) {
    db.run("UPDATE links SET active = 0 WHERE user_id = ? AND provider = 'steam'", userId);
    return {};
  }
  forgetImports(userId, "steam");
  unlink(userId, "steam");
  return {};
});

route("GET", PATH, (ctx) => {
  const userId = requireUser(ctx);
  const row = linkOf(userId, "steam");
  if (!row) return { connected: false };
  const run = latestRun(userId, "steam");
  return {
    connected: row.active === 1, snapshotPreserved: row.active !== 1, steamId64: row.account_id, username: row.name, avatarUrl: row.picture, lastSyncedAt: row.synced_at,
    latestSyncRun: run ? { id: run.id, status: run.status, createdAt: run.created_at, completedAt: run.completed_at } : null,
  };
});

function linked(ctx: Ctx): string {
  const userId = requireUser(ctx);
  if (linkOf(userId, "steam")?.active !== 1) throw new ApiError(409, "profile/steam-not-connected");
  return userId;
}
function unlocksOf(list: unknown) {
  if (!Array.isArray(list)) return undefined;
  return list.flatMap((entry: Row) => {
    const at = Date.parse(String(entry?.unlockTime ?? ""));
    return typeof entry?.name === "string" && entry.name && entry.name.length <= 300 && at > 0 ? [{ name: entry.name, at: Math.min(at, Date.now()) }] : [];
  });
}
/** A big game comes in several parts, each with some of its achievements. */
export function readSteam(rows: Row[]): ImportedGame[] {
  const games = new Map<string, ImportedGame>();
  for (const row of rows) {
    const objectId = String(row?.steamAppId ?? "");
    if (!/^[1-9]\d{0,9}$/.test(objectId)) continue;
    const unlocks = unlocksOf(row.achievements);
    const before = games.get(objectId);
    if (before) {
      if (unlocks) before.unlocks = [...(before.unlocks ?? []), ...unlocks];
      continue;
    }
    games.set(objectId, {
      objectId, title: typeof row.name === "string" && row.name.trim() ? row.name.trim().slice(0, 300) : null, seconds: secondsOf(row.playTimeInSeconds), lastPlayed: pastDate(row.lastPlayedAt),
      ...(unlocks ? { unlocks } : {}),
    });
  }
  return [...games.values()];
}
const pending = (ctx: Ctx, userId: string) => pendingRun(userId, "steam", ctx.params.run!);

route("POST", `${PATH}/sync`, (ctx) => ({ syncRunId: startRun(linked(ctx), "steam", "MANUAL") }));
route("DELETE", `${PATH}/sync/:run`, (ctx) => {
  cancelRun(requireUser(ctx), "steam", ctx.params.run!);
  return {};
});
route("PUT", `${PATH}/sync/:run/snapshot/chunks/:index`, async (ctx) => {
  keepPart(pending(ctx, linked(ctx)), ctx.params.index, await ctx.json());
  return {};
});
route("POST", `${PATH}/sync/:run/snapshot/commit`, (ctx) => {
  const userId = linked(ctx);
  finishRun(userId, "steam", pending(ctx, userId), readSteam);
  return {};
});
/** One game, from its page or when it closes. */
route("PUT", `${PATH}/games/:app`, async (ctx) => {
  const userId = linked(ctx);
  const body = await ctx.json();
  const app = str(ctx.params.app, "game/bad-object-id", 10);
  const [game] = readSteam([{ ...body, steamAppId: app }]);
  if (!game) throw new ApiError(400, "game/bad-object-id");
  importGames(userId, "steam", [game], false);
  return {};
});
