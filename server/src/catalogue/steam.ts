// The Steam catalogue, from Steam's public store API (no key needed).

import { log, logError, sleep } from "../util.ts";
import { cached, forget, forgetUnseen, keep, saveGames, STEAM_GENRES, type GameInput } from "./games.ts";

const API = "https://api.steampowered.com";
const PAGE = 1000;
const REQUEST = {
  include_assets: true, include_release: true, include_tag_count: 20, include_platforms: true, include_reviews: true,
  include_basic_info: true,
};
const LANGUAGES: Record<string, string> = {
  en: "english", fr: "french", es: "spanish", pt: "brazilian", ru: "russian", de: "german", it: "italian", pl: "polish",
  tr: "turkish", uk: "ukrainian", ja: "japanese", ko: "koreana", zh: "schinese", nl: "dutch", cs: "czech", hu: "hungarian",
};
export const steamLanguage = (locale: string | null) => LANGUAGES[(locale ?? "en").toLowerCase().split(/[-_]/)[0]!] ?? "english";
const GENRES = new Map(STEAM_GENRES);

export async function getJson(url: string, timeoutMs = 30_000): Promise<any> {
  const response = await fetch(url, {
    signal: AbortSignal.timeout(timeoutMs),
    headers: { "User-Agent": "marelle-server", Accept: "application/json" },
  });
  if (!response.ok) throw new Error(`${new URL(url).host} answered ${response.status}`);
  return response.json();
}
const store = (method: string, input: object) =>
  getJson(`${API}/${method}/v1/?input_json=${encodeURIComponent(JSON.stringify(input))}`, 20_000);

export function toGame(item: any): GameInput | null {
  if (!item?.appid || !item.name || item.success !== 1) return null;
  const names = (list: any[] | undefined) => [...new Set((list ?? []).map((entry) => String(entry.name ?? "").trim()).filter(Boolean))];
  const tags: number[] = item.tagids ?? [];
  const reviews = item.reviews?.summary_filtered;
  const assets = item.assets ?? {};
  return {
    shop: "steam",
    objectId: String(item.appid),
    title: String(item.name).trim(),
    released: item.release?.steam_release_date || null,
    popularity: reviews?.review_count ?? 0,
    // A few reviews say little: pull the score towards the average
    rating: reviews?.review_count ? (reviews.percent_positive * reviews.review_count + 70 * 50) / (reviews.review_count + 50) : null,
    achievements: (item.categories?.feature_categoryids ?? []).includes(22),
    deck: item.platforms?.steam_deck_compat_category ?? 0,
    adult: (item.content_descriptorids ?? []).includes(3),
    description: item.basic_info?.short_description || null,
    developers: names(item.basic_info?.developers),
    publishers: names(item.basic_info?.publishers),
    genres: tags.filter((tag) => GENRES.has(tag)).map((tag) => GENRES.get(tag)!),
    tags,
    assets: {
      format: assets.asset_url_format, header: assets.header, cover: assets.library_capsule_2x ?? assets.library_capsule,
      hero: assets.library_hero, icon: assets.community_icon,
    },
  };
}

export async function fetchItems(appIds: string[], language = "english"): Promise<any[]> {
  const answer = await store("IStoreBrowseService/GetItems", {
    ids: appIds.map((id) => ({ appid: Number(id) })),
    context: { language, country_code: "US" },
    data_request: REQUEST,
  });
  return answer.response?.store_items ?? [];
}

/** Every released game, 1000 at a time, or only the first `pages` of the most popular. */
/** How far the whole list got: a PC is often turned off before the end. */
const PROGRESS = "job-progress:steam";

export async function syncSteam(pages = Infinity) {
  const whole = pages === Infinity;
  const started = whole ? cached<{ run: number; page: number; skipped: number; saved: number }>(PROGRESS, 24 * 60 * 60 * 1000) : undefined;
  const run = started?.run ?? Date.now();
  // By popularity, Steam repeats some games from page to page and never gives others
  const sort = whole ? 1 : 10;
  const before = started?.saved ?? 0;
  const saved = new Set<string>();
  let total = Infinity;
  let skipped = started?.skipped ?? 0;
  for (let page = started?.page ?? 0; page < pages && page * PAGE < total; page++) {
    const input = {
      query: { start: page * PAGE, count: PAGE, sort, filters: { released_only: true, type_filters: { include_games: true } } },
      context: { language: "english", country_code: "US" },
      data_request: REQUEST,
    };
    let answer: any;
    for (let attempt = 1; ; attempt++) {
      try {
        answer = (await store("IStoreQueryService/Query", input)).response;
        break;
      } catch (error) {
        logError(`Steam page ${page + 1}, try ${attempt}`, error);
        if (attempt === 5) {
          // One page Steam won't give doesn't cost the others; several mean Steam is down
          if (page === (started?.page ?? 0) || ++skipped > 3) throw error;
          break;
        }
        await sleep(attempt === 1 ? 2000 : attempt * 15_000);
      }
    }
    if (!answer) continue;
    total = answer.metadata?.total_matching_records ?? 0;
    const games = (answer.store_items ?? []).map(toGame).filter((game: GameInput | null) => game !== null);
    if (games.length === 0) break;
    saveGames(games, run);
    for (const game of games) saved.add(game.objectId);
    if (whole) keep(PROGRESS, { run, page: page + 1, skipped, saved: before + saved.size });
    if ((page + 1) % 25 === 0) log(`Catalogue: ${before + saved.size} of ${total} Steam games`);
    await sleep(1500);
  }
  // Pages shift while they are read: only a run that saw nearly everything may forget games
  if (whole && skipped === 0 && before + saved.size > total * 0.95) forgetUnseen("steam", run);
  if (whole) forget(PROGRESS);
  return before + saved.size;
}

/** Steam's most played games and its best sellers of the week, for the home page. */
export async function syncCharts() {
  const played = await getJson(`${API}/ISteamChartsService/GetMostPlayedGames/v1/`);
  const hot: string[] = (played.response?.ranks ?? []).map((rank: any) => String(rank.appid));
  const sellers = await store("IStoreTopSellersService/GetWeeklyTopSellers", {
    country_code: "US", context: { language: "english", country_code: "US" }, page_start: 0, page_count: 100,
  });
  const weekly: string[] = (sellers.response?.ranks ?? []).map((rank: any) => String(rank.appid));
  for (let i = 0; i < hot.length; i += 50) {
    const items = await fetchItems(hot.slice(i, i + 50));
    saveGames(items.filter((item) => item.type === 0).map(toGame).filter((game) => game !== null), Date.now());
  }
  if (hot.length) keep("chart:hot", hot);
  if (weekly.length) keep("chart:weekly", weekly);
}

/** A game's achievements with Steam's own names, texts in `locale`. */
export async function fetchAchievements(appId: string, locale: string | null) {
  const answer = await getJson(`${API}/IPlayerService/GetGameAchievements/v1/?appid=${appId}&language=${steamLanguage(locale)}`, 15_000);
  const icons = `https://cdn.steamstatic.com/steamcommunity/public/images/apps/${appId}/`;
  return (answer.response?.achievements ?? [])
    .filter((entry: any) => !entry.archived)
    .map((entry: any) => {
      const percent = Number(entry.player_percent_unlocked);
      return {
        name: entry.internal_name,
        displayName: entry.localized_name || entry.internal_name,
        description: entry.localized_desc ?? "",
        icon: entry.icon ? icons + entry.icon : "",
        icongray: entry.icon_gray ? icons + entry.icon_gray : "",
        hidden: entry.hidden === true,
        globalUnlockPercentage: Number.isFinite(percent) ? percent : null,
        points: points(percent),
      };
    });
}

/** This server's points: 5 for what everybody unlocks, up to 100 for the rarest. */
export function points(percent: number) {
  if (!Number.isFinite(percent)) return 10;
  return Math.min(100, Math.max(5, Math.round((12 * Math.log2(100 / Math.max(percent, 0.1))) / 5) * 5));
}
