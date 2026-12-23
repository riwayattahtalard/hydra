import { requireUser, seal } from "../auth.ts";
import { db } from "../db.ts";
import { ApiError, rateLimit, route, type Ctx } from "../http.ts";
import { link, linkOf, unlink } from "../imports.ts";
import { requireRow } from "../library.ts";
import { ask, syncLibrary, syncProgress, wrongPassword } from "../retroachievements.ts";
import { logError } from "../util.ts";

const NAME = "retroachievements";
const PATH = `/profile/integrations/${NAME}`;
const status = (userId: string) => {
  const row = linkOf(userId, NAME);
  return row ? { connected: true, username: row.name, retroAchievementsAccountStatus: row.status } : { connected: false };
};

route("GET", PATH, (ctx) => status(requireUser(ctx)));
route("POST", `${PATH}/connect`, async (ctx) => {
  const userId = requireUser(ctx);
  const body = await ctx.json();
  const text = (value: unknown) => (typeof value === "string" && value.length <= 200 ? value.trim() : "");
  const [username, password, key] = [text(body.username), typeof body.password === "string" ? body.password.slice(0, 200) : "", text(body.webApiKey)];
  if (!username || !password || !key) throw new ApiError(400, "profile/retroachievements-missing-credentials");
  rateLimit(`retro-link:${userId}`, 10, 10 * 60_000);
  // The password is only checked, never kept
  if (await wrongPassword(username, password)) throw new ApiError(400, "profile/retroachievements-invalid-password");
  let name = username;
  try {
    name = String((await ask("GetUserProfile", key, { u: username })).User ?? username);
  } catch (error) {
    if (error instanceof ApiError) throw new ApiError(400, error.code);
    logError("RetroAchievements", error);
    throw new ApiError(503, "profile/retroachievements-unavailable");
  }
  link(userId, NAME, { id: name.toLowerCase(), name, secret: seal(key) });
  void syncLibrary(userId);
  return status(userId);
});
route("DELETE", PATH, (ctx) => {
  const userId = requireUser(ctx);
  unlink(userId, NAME);
  if (ctx.query.get("deleteAchievements") === "true") db.run("DELETE FROM unlocks WHERE user_id = ? AND origin = ?", userId, NAME);
  return {};
});
/** The app saw new unlocks at the end of a game: read them here too. */
route("POST", "/profile/games/:shop/:objectId/retroachievements/sync", (ctx: Ctx) => {
  const userId = requireUser(ctx);
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  if (shop !== "launchbox") throw new ApiError(400, "game/bad-shop");
  requireRow(userId, shop, objectId);
  rateLimit(`retro-sync:${userId}`, 60, 10 * 60_000);
  void syncProgress(userId, objectId).catch((error) => logError("RetroAchievements", error));
  return {};
});
