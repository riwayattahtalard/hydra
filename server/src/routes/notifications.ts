import { requireUser } from "../auth.ts";
import { db } from "../db.ts";
import { ApiError, route, skip, take } from "../http.ts";
import { publicImage } from "../files.ts";
import { publish } from "../realtime.ts";
import { longId, nowIso, parseJson } from "../util.ts";

export function notify(userId: string, type: string, variables: Record<string, string>, picture: string | null = null, url: string | null = null) {
  db.run("INSERT INTO notifications (id, user_id, type, variables, picture, url, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)", longId(), userId, type, JSON.stringify(variables), picture, url, nowIso());
  db.run("DELETE FROM notifications WHERE user_id = ? AND id NOT IN (SELECT id FROM notifications WHERE user_id = ? ORDER BY created_at DESC LIMIT 200)", userId, userId);
  publish(userId, "notification", {});
}

route("GET", "/profile/notifications", (ctx) => {
  const userId = requireUser(ctx);
  const where = `user_id = ?${ctx.query.get("filter") === "unread" ? " AND is_read = 0" : ""}`;
  const [size, from] = [take(ctx, 20, 100), skip(ctx)];
  const total = db.get(`SELECT COUNT(*) AS n FROM notifications WHERE ${where}`, userId)!.n as number;
  const rows = db.all(`SELECT * FROM notifications WHERE ${where} ORDER BY created_at DESC, id LIMIT ? OFFSET ?`, userId, size, from);
  return {
    notifications: rows.map((row) => ({
      id: row.id, type: row.type, variables: parseJson(row.variables, {}), pictureUrl: publicImage(ctx.base, row.picture), url: row.url,
      isRead: row.is_read === 1, priority: 1, createdAt: row.created_at,
    })),
    pagination: { total, take: size, skip: from, hasMore: from + rows.length < total },
  };
});
route("GET", "/profile/notifications/count", (ctx) => ({
  count: db.get("SELECT COUNT(*) AS n FROM notifications WHERE user_id = ? AND is_read = 0", requireUser(ctx))!.n,
}));
route("PATCH", "/profile/notifications/all/read", (ctx) => {
  db.run("UPDATE notifications SET is_read = 1 WHERE user_id = ?", requireUser(ctx));
  return {};
});
route("PATCH", "/profile/notifications/:id/read", (ctx) => {
  const { changes } = db.run("UPDATE notifications SET is_read = 1 WHERE user_id = ? AND id = ?", requireUser(ctx), ctx.params.id);
  if (!changes) throw new ApiError(404, "notification/not-found");
  return {};
});
route("DELETE", "/profile/notifications/all", (ctx) => {
  db.run("DELETE FROM notifications WHERE user_id = ?", requireUser(ctx));
  return {};
});
route("DELETE", "/profile/notifications/:id", (ctx) => {
  db.run("DELETE FROM notifications WHERE user_id = ? AND id = ?", requireUser(ctx), ctx.params.id);
  return {};
});
