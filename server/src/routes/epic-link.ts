// The Epic Games account of a user: the app signs in at Epic and reads the
// library; here the account is checked with Epic, then its games and play
// times join the library. Epic keeps its achievement lists behind a browser
// check, so achievements stay out.

import { requireUser } from "../auth.ts";
import { type Row } from "../db.ts";
import { ApiError, rateLimit, route, str, type Ctx } from "../http.ts";
import { cancelRun, finishRun, forgetImports, importGames, keepPart, latestRun, link, linkOf, pendingRun, secondsOf, startRun, unlink, type ImportedGame } from "../imports.ts";
import { db } from "../db.ts";
import { parseJson } from "../util.ts";

const PATH = "/profile/integrations/epic";
const VERIFY = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/verify";

const runView = (run: Row) => ({
  id: run.id, trigger: run.trigger_name, status: run.status, gamesCount: run.games_count, error: null,
  startedAt: run.created_at, completedAt: run.completed_at, createdAt: run.created_at,
});
function status(userId: string) {
  const row = linkOf(userId, "epic");
  if (!row) return { connected: false };
  const run = latestRun(userId, "epic");
  return {
    connected: true, connectionId: row.id, epicAccountId: row.account_id, displayName: row.name, connectedAt: row.created_at,
    capabilities: { dlcSnapshotVersion: 1 }, lastSyncedAt: row.synced_at, latestSyncRun: run ? runView(run) : null,
  };
}
/** The account behind the token, as Epic says. The token is used once and never kept. */
async function verified(token: string): Promise<string> {
  let answer: Response;
  try {
    answer = await fetch(VERIFY, { headers: { Authorization: `bearer ${token}` }, signal: AbortSignal.timeout(20_000) });
  } catch {
    throw new ApiError(503, "profile/epic-unavailable");
  }
  if (answer.status >= 500) throw new ApiError(503, "profile/epic-unavailable");
  const body = answer.ok ? ((await answer.json().catch(() => ({}))) as Row) : {};
  if (typeof body.account_id !== "string") throw new ApiError(422, "profile/epic-auth-failed");
  return body.account_id.toLowerCase();
}

route("GET", PATH, (ctx) => status(requireUser(ctx)));
route("POST", PATH, async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const id = str(body.epicAccountId, "profile/epic-bad-account", 32, 32).toLowerCase();
  const name = str(body.displayName, "profile/epic-bad-account", 128);
  const token = str(body.accessToken, "profile/epic-bad-account", 8192);
  if (!/^[0-9a-f]{32}$/.test(id) || !/^[\x21-\x7e]+$/.test(token)) throw new ApiError(400, "profile/epic-bad-account");
  rateLimit(`epic-link:${userId}`, 20, 60 * 60_000);
  if (linkOf(userId, "epic") && linkOf(userId, "epic")!.account_id !== id) throw new ApiError(409, "profile/epic-disconnect-required");
  if ((await verified(token)) !== id) throw new ApiError(422, "profile/epic-auth-failed");
  link(userId, "epic", { id, name });
  return status(userId);
});
/** The user, whose link is still the one the app knows. */
function linked(ctx: Ctx, connectionId: unknown): string {
  const userId = requireUser(ctx);
  const row = linkOf(userId, "epic");
  if (!row) throw new ApiError(409, "profile/epic-not-connected");
  if (row.id !== connectionId) throw new ApiError(409, "profile/epic-connection-changed");
  return userId;
}
route("DELETE", PATH, (ctx) => {
  const userId = linked(ctx, ctx.query.get("connectionId"));
  forgetImports(userId, "epic");
  unlink(userId, "epic");
  return {};
});

const texts = (value: unknown, max: number) => (Array.isArray(value) ? value.filter((entry) => typeof entry === "string" && entry && entry.length <= 200).slice(0, max) : []) as string[];
export function readEpic(rows: Row[]): ImportedGame[] {
  const games = new Map<string, ImportedGame>();
  for (const row of rows) {
    const [namespace, item] = [String(row?.namespace ?? ""), String(row?.catalogItemId ?? "")];
    const artifactIds = texts(row?.artifactIds, 200);
    if (!namespace || !item || namespace.length + item.length > 199 || !artifactIds.length) continue;
    const objectId = `${namespace}:${item}`;
    games.set(objectId, {
      objectId, title: typeof row.name === "string" && row.name.trim() ? row.name.trim().slice(0, 300) : null, seconds: secondsOf(row.playTimeInSeconds), lastPlayed: null,
      details: { artifactIds, ...(Array.isArray(row.dlcs) ? { dlcs: row.dlcs.slice(0, 500) } : {}) },
    });
  }
  return [...games.values()];
}

route("POST", `${PATH}/sync`, async (ctx) => {
  const body = await ctx.json();
  const trigger = ["FIRST_LINK", "STARTUP", "MANUAL"].includes(body.trigger) ? body.trigger : "MANUAL";
  return { syncRunId: startRun(linked(ctx, body.connectionId), "epic", trigger) };
});
route("GET", `${PATH}/sync/:run`, (ctx) => {
  const run = db.get("SELECT * FROM sync_runs WHERE id = ? AND user_id = ? AND provider = 'epic'", ctx.params.run, requireUser(ctx));
  if (!run) throw new ApiError(404, "profile/sync-run-not-found");
  return runView(run);
});
route("DELETE", `${PATH}/sync/:run`, (ctx) => {
  cancelRun(requireUser(ctx), "epic", ctx.params.run!);
  return {};
});
route("PUT", `${PATH}/sync/:run/snapshot/chunks/:index`, async (ctx) => {
  const body = await ctx.json();
  keepPart(pendingRun(linked(ctx, body.connectionId), "epic", ctx.params.run!), ctx.params.index, body);
  return {};
});
route("POST", `${PATH}/sync/:run/snapshot/commit`, async (ctx) => {
  const userId = linked(ctx, (await ctx.json()).connectionId);
  finishRun(userId, "epic", pendingRun(userId, "epic", ctx.params.run!), readEpic);
  return {};
});
/** Which games have achievements to read: none, see above. */
route("POST", `${PATH}/achievement-targets`, async (ctx) => {
  const body = await ctx.json();
  linked(ctx, body.connectionId);
  return { targets: texts(body.objectIds, 1000).map((objectId) => ({ objectId, status: "unsupported", achievementSandboxId: null })) };
});
route("PUT", `${PATH}/games/:objectId`, async (ctx) => {
  const body = await ctx.json();
  const userId = linked(ctx, body.connectionId);
  const objectId = ctx.params.objectId!;
  const known = db.get("SELECT * FROM imports WHERE user_id = ? AND provider = 'epic' AND object_id = ?", userId, objectId);
  if (!known) throw new ApiError(404, "game/not-found");
  importGames(userId, "epic", [{ objectId, title: null, seconds: secondsOf(body.playTimeInSeconds), lastPlayed: null, details: parseJson(known.details, {}) }], false);
  return {};
});
