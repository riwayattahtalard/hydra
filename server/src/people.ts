// What people see of each other: images, friendships, blocks, visibility.

import { db, type Row } from "./db.ts";
import { publicImage } from "./files.ts";
import { ApiError } from "./http.ts";

export const findUser = (id: string) => db.get("SELECT * FROM users WHERE id = ?", id);

export function card(base: string, user: Row) {
  return {
    id: user.id as string,
    displayName: user.display_name as string,
    profileImageUrl: publicImage(base, user.profile_image),
    backgroundImageUrl: publicImage(base, user.background_image),
  };
}

export const friendship = (a: string, b: string) =>
  db.get("SELECT * FROM friendships WHERE (a = ? AND b = ?) OR (a = ? AND b = ?)", a, b, b, a);
export const areFriends = (a: string, b: string) => friendship(a, b)?.status === "ACCEPTED";
export const hasBlocked = (who: string, whom: string) =>
  db.get("SELECT 1 FROM blocks WHERE user_id = ? AND blocked_id = ?", who, whom) !== undefined;

export const friendIds = (userId: string): string[] =>
  db
    .all("SELECT CASE WHEN a = ? THEN b ELSE a END AS id FROM friendships WHERE status = 'ACCEPTED' AND (a = ? OR b = ?)", userId, userId, userId)
    .map((row) => row.id);

/** The person, or 404 for whom they blocked (and for a wrong id). */
export function visibleUser(viewer: string | null, id: string): Row {
  const user = findUser(id);
  if (!user || (viewer && viewer !== id && hasBlocked(id, viewer))) throw new ApiError(404, "user/not-found");
  return user;
}

export function canSeeProfile(viewer: string | null, user: Row): boolean {
  if (viewer === user.id || user.profile_visibility === "PUBLIC") return true;
  return user.profile_visibility === "FRIENDS" && viewer !== null && areFriends(viewer, user.id);
}
/** The person, whose library and achievements the viewer may see. */
export function openUser(viewer: string | null, id: string): Row {
  const user = visibleUser(viewer, id);
  if (!canSeeProfile(viewer, user)) throw new ApiError(403, "user/private-profile");
  return user;
}
