import type {
  CatalogueSearchResult,
  CustomGameArtworkCandidate,
  ExtendedRecompCatalogItem,
  ShopAssets,
} from "@types";

export const normalizeArtworkSearchQuery = (query: string) =>
  query
    .replace(/\.[a-z0-9]{2,5}$/i, "")
    .replace(/[_-]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();

export const mergeCustomGameArtworkCandidates = (
  catalogueMatches: Array<{
    edge: CatalogueSearchResult;
    assets: ShopAssets | null;
  }>,
  recompEntries: ExtendedRecompCatalogItem[],
  limit = 8
): CustomGameArtworkCandidate[] => {
  const seen = new Set<string>();
  const results: CustomGameArtworkCandidate[] = [];

  for (const { edge, assets } of catalogueMatches) {
    const key = `${edge.shop}:${edge.objectId}`;
    if (seen.has(key)) continue;
    const coverImageUrl =
      assets?.coverImageUrl ??
      assets?.libraryImageUrl ??
      edge.libraryImageUrl ??
      null;
    const libraryHeroImageUrl = assets?.libraryHeroImageUrl ?? coverImageUrl;
    const iconUrl = assets?.iconUrl ?? coverImageUrl;
    if (!coverImageUrl && !iconUrl && !libraryHeroImageUrl) continue;

    seen.add(key);
    results.push({
      id: key,
      title: assets?.title || edge.title,
      shop: edge.shop,
      objectId: edge.objectId,
      iconUrl,
      coverImageUrl,
      libraryImageUrl: assets?.libraryImageUrl ?? coverImageUrl,
      libraryHeroImageUrl,
      logoImageUrl: assets?.logoImageUrl ?? null,
      badgeLabel: edge.shop === "launchbox" ? "Console" : "PC",
    });
  }

  for (const entry of recompEntries) {
    const key = `recomp:${entry.slug}`;
    if (seen.has(key)) continue;
    const coverImageUrl = entry.coverUrl ?? entry.heroUrl ?? null;
    const iconUrl = entry.iconUrl ?? coverImageUrl;
    if (!coverImageUrl && !iconUrl && !entry.heroUrl) continue;

    seen.add(key);
    results.push({
      id: key,
      title: entry.gameTitle || entry.name,
      shop: "custom",
      objectId: entry.slug,
      iconUrl,
      coverImageUrl,
      libraryImageUrl: coverImageUrl,
      libraryHeroImageUrl: entry.heroUrl ?? coverImageUrl,
      logoImageUrl: entry.logoUrl ?? null,
      badgeLabel: entry.originName || "Recomp",
    });
  }

  return results.slice(0, limit);
};
