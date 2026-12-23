// Marelle's own profile badges: earned from what the server already counts,
// given once, never taken back.

import { cached } from "./catalogue/games.ts";
import { db } from "./db.ts";
import { drawPng } from "./draw.ts";
import { ApiError, HANDLED, route } from "./http.ts";
import { STREAK_SECONDS, streaks } from "./leaderboards.ts";
import { friendIds } from "./people.ts";
import { notify } from "./routes/notifications.ts";

type Tier = "bronze" | "silver" | "gold";
interface Badge { name: string; needs: number; count: keyof Counts; tier: Tier; icon: keyof typeof ICONS; fr: [string, string]; en: [string, string] }
interface Counts { hours: number; games: number; achievements: number; perfect: number; streak: number; friends: number; screenshots: number; reviews: number; first: number }

const ICONS = {
  clock: "M29 52a19 19 0 1 1 38 0a19 19 0 1 1-38 0zM48 41v11l8 6",
  games: "M34 35h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8a3 3 0 0 1-3-3v-8a3 3 0 0 1 3-3zM54 35h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8a3 3 0 0 1-3-3v-8a3 3 0 0 1 3-3zM34 55h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8a3 3 0 0 1-3-3v-8a3 3 0 0 1 3-3zM54 55h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-8a3 3 0 0 1-3-3v-8a3 3 0 0 1 3-3z",
  cup: "M36 33h24v13a12 12 0 0 1-24 0zM36 37h-7c0 8 3 12 8 12M60 37h7c0 8-3 12-8 12M48 58v9M39 70h18",
  star: "M48 31l6 14 15 1-11.500 10 3.500 15-13-8-13 8 3.500-15L27 46l15-1z",
  flame: "M49 30c2 10 15 14 15 27a16 16 0 0 1-32 0c0-6 4-9 6-13 2 4 4 5 6 6 0-8 1-14 5-20z",
  people: "M32 43a8 8 0 1 1 16 0a8 8 0 1 1-16 0zM26 69c0-9 6-14 14-14s14 5 14 14M57 36a8 8 0 0 1 0 15M60 56c6 1 10 6 10 13",
  camera: "M29 42h9l4-6h12l4 6h9v26H29zM40 54a8 8 0 1 1 16 0a8 8 0 1 1-16 0z",
  pen: "M32 69l3-12 24-24 9 9-24 24zM53 39l9 9",
  heart: "M48 69L32 53a10 10 0 0 1 16-12 10 10 0 0 1 16 12z",
};
/** Outside, inside, and the drawing. */
const COLORS: Record<Tier, [string, string, string]> = {
  bronze: ["#f2a97b", "#3a2430", "#f7c4a3"], silver: ["#b9a3e3", "#2f2440", "#d9ccf5"], gold: ["#e8f15b", "#35301f", "#f1f79a"],
};

const hours = (needs: number, tier: Tier, fr: string, en: string): Badge =>
  ({ name: `playtime-${needs}`, needs, count: "hours", tier, icon: "clock", fr: [fr, `Jouer ${needs} heures en tout.`], en: [en, `Play for ${needs} hours in all.`] });
const some = (group: string, count: keyof Counts, icon: keyof typeof ICONS, list: [number, Tier, string, string, string, string][]): Badge[] =>
  list.map(([needs, tier, fr, frText, en, enText]) => ({ name: `${group}-${needs}`, needs, count, tier, icon, fr: [fr, frText], en: [en, enText] }));

export const BADGES: Badge[] = [
  hours(10, "bronze", "Première case", "First square"), hours(100, "bronze", "En pleine partie", "In full swing"),
  hours(500, "silver", "Infatigable", "Tireless"), hours(1000, "gold", "Mille heures", "A thousand hours"),
  ...some("library", "games", "games", [
    [10, "bronze", "Petite étagère", "Avoir 10 jeux dans sa bibliothèque.", "Small shelf", "Have 10 games in your library."],
    [50, "silver", "Belle étagère", "Avoir 50 jeux dans sa bibliothèque.", "Fine shelf", "Have 50 games in your library."],
    [100, "gold", "Collection", "Avoir 100 jeux dans sa bibliothèque.", "Collection", "Have 100 games in your library."],
  ]),
  ...some("achievements", "achievements", "cup", [
    [10, "bronze", "Premiers succès", "Débloquer 10 succès.", "First achievements", "Unlock 10 achievements."],
    [100, "silver", "Chasse aux succès", "Débloquer 100 succès.", "Achievement hunt", "Unlock 100 achievements."],
    [1000, "gold", "Mille succès", "Débloquer 1000 succès.", "A thousand achievements", "Unlock 1000 achievements."],
  ]),
  ...some("perfect", "perfect", "star", [
    [1, "silver", "Jeu terminé à 100 %", "Débloquer tous les succès d'un jeu.", "Perfect game", "Unlock every achievement of a game."],
    [10, "gold", "Perfectionniste", "Débloquer tous les succès de 10 jeux.", "Perfectionist", "Unlock every achievement of 10 games."],
  ]),
  ...some("streak", "streak", "flame", [
    [7, "bronze", "Une semaine d'affilée", "Jouer 7 jours de suite.", "A week in a row", "Play 7 days in a row."],
    [30, "silver", "Un mois d'affilée", "Jouer 30 jours de suite.", "A month in a row", "Play 30 days in a row."],
    [100, "gold", "Cent jours", "Jouer 100 jours de suite.", "A hundred days", "Play 100 days in a row."],
  ]),
  ...some("friends", "friends", "people", [
    [1, "bronze", "À deux", "Ajouter un premier ami.", "Two of us", "Add a first friend."],
    [5, "silver", "Toute la bande", "Avoir 5 amis.", "The whole crew", "Have 5 friends."],
  ]),
  ...some("screenshots", "screenshots", "camera", [
    [1, "bronze", "Première photo", "Partager une capture d'écran.", "First picture", "Share a screenshot."],
    [25, "silver", "Photographe", "Partager 25 captures d'écran.", "Photographer", "Share 25 screenshots."],
  ]),
  ...some("reviews", "reviews", "pen", [
    [1, "bronze", "Premier avis", "Écrire un avis sur un jeu.", "First review", "Review a game."],
    [10, "silver", "Critique", "Écrire 10 avis.", "Critic", "Write 10 reviews."],
  ]),
  { name: "first-player", needs: 1, count: "first", tier: "gold", icon: "heart", fr: ["De la première heure", "Faire partie des 20 premiers comptes de ce serveur."], en: ["There from the start", "Be one of this server's first 20 accounts."] },
];

function counts(userId: string): Counts {
  const one = (sql: string, ...args: any[]) => (db.get(sql, ...args)?.n ?? 0) as number;
  const perfect = db.all("SELECT object_id, COUNT(*) AS n FROM unlocks WHERE user_id = ? AND shop = 'steam' GROUP BY object_id", userId).filter((row) => {
    const all = Object.keys(cached<Record<string, number>>(`points:${row.object_id}`) ?? {}).length;
    return all > 0 && row.n >= all;
  }).length;
  const days = db.all(`SELECT day FROM play_days WHERE user_id = ? GROUP BY day HAVING SUM(seconds) >= ${STREAK_SECONDS}`, userId).map((row) => row.day as string);
  return {
    hours: one("SELECT SUM(play_time + import_time) AS n FROM library WHERE user_id = ?", userId) / 3600,
    games: one("SELECT COUNT(*) AS n FROM library WHERE user_id = ?", userId),
    achievements: one("SELECT COUNT(*) AS n FROM unlocks WHERE user_id = ?", userId),
    perfect,
    streak: streaks(days).best,
    friends: friendIds(userId).length,
    screenshots: one("SELECT COUNT(*) AS n FROM screenshots WHERE user_id = ? AND done = 1 AND visibility <> 'PRIVATE'", userId),
    reviews: one("SELECT COUNT(*) AS n FROM reviews WHERE user_id = ? AND parent_id IS NULL", userId),
    first: one("SELECT COUNT(*) < 20 AS n FROM users WHERE created_at < (SELECT created_at FROM users WHERE id = ?)", userId),
  };
}

/** Gives the badges just earned. Several at once (an import) make one notification. */
export function giveBadges(userId: string) {
  const have = new Set(db.all("SELECT name FROM user_badges WHERE user_id = ?", userId).map((row) => row.name as string));
  const missing = BADGES.filter((badge) => !have.has(badge.name));
  if (!missing.length) return;
  const now = counts(userId);
  const earned = missing.filter((badge) => now[badge.count] >= badge.needs);
  for (const badge of earned) db.run("INSERT OR IGNORE INTO user_badges VALUES (?, ?, ?)", userId, badge.name, Date.now());
  const rank = { bronze: 0, silver: 1, gold: 2 };
  const best = earned.sort((a, b) => rank[b.tier] - rank[a.tier] || b.needs - a.needs)[0];
  if (best) notify(userId, "BADGE_RECEIVED", { badgeName: best.name }, null, `/profile/${userId}`);
}

/** A person's badges, for their profile. */
export function badgesOf(userId: string) {
  const order = new Map(BADGES.map((badge, index) => [badge.name, index]));
  const rows = db.all("SELECT name, unlocked_at FROM user_badges WHERE user_id = ?", userId)
    .filter((row) => order.has(row.name)).sort((a, b) => order.get(b.name)! - order.get(a.name)!);
  return { badges: rows.map((row) => row.name as string), badgesDetails: rows.map((row) => ({ badge: row.name, unlockedAt: new Date(row.unlocked_at).toISOString() })) };
}

route("GET", "/badges", (ctx) => {
  const french = (ctx.query.get("locale") ?? "").toLowerCase().startsWith("fr");
  return BADGES.map((badge) => {
    const [title, description] = french ? badge.fr : badge.en;
    return { name: badge.name, title, description, badge: { url: `${ctx.base}/badges/${badge.name}.png` } };
  });
});
const pictures = new Map<string, Buffer>();
route("GET", "/badges/:file", (ctx) => {
  const badge = BADGES.find((entry) => `${entry.name}.png` === ctx.params.file);
  if (!badge) throw new ApiError(404, "badge/not-found");
  const [edge, ground, line] = COLORS[badge.tier];
  const key = `${badge.tier} ${badge.icon}`;
  // Marelle's dome: a square cell whose top is round
  const picture = pictures.get(key) ?? drawPng([
    { path: "M8 46a40 40 0 0 1 80 0v32a12 12 0 0 1-12 12H20A12 12 0 0 1 8 78z", color: edge },
    { path: "M14 46a34 34 0 0 1 68 0v31a7 7 0 0 1-7 7H21a7 7 0 0 1-7-7z", color: ground },
    { path: ICONS[badge.icon], color: line, line: 4 },
  ], 96, 192);
  pictures.set(key, picture);
  ctx.res.writeHead(200, { "Content-Type": "image/png", "Content-Length": picture.length, "Cache-Control": "public, max-age=86400" }).end(picture);
  return HANDLED;
});
