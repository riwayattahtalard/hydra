import type { ExtendedRecompCatalogItem } from "@types";

export const SKIPPED_RECOMP_SCAN_FOLDERS = new Set([
  "__macosx",
  "$recycle.bin",
  "system volume information",
  "hydra",
  "rom",
  "roms",
]);

export const RECOMP_METADATA_FILES = [
  "recomplauncher.json",
  "manifest.json",
  ".recomp.json",
  "app.json",
];

export interface RecompFolderMatchIndex {
  byExactId: Map<string, ExtendedRecompCatalogItem>;
  byNormalizedName: Map<string, ExtendedRecompCatalogItem>;
  byNormalizedGameTitle: Map<string, ExtendedRecompCatalogItem>;
  byStrippedKey: Map<string, ExtendedRecompCatalogItem>;
}

export interface RecompFolderMetadataHints {
  ids: string[];
  names: string[];
  executables?: string[];
}

export const normalizeRecompMatchKey = (value: string) =>
  value.toLowerCase().replace(/[^a-z0-9]/g, "");

const stripRecompVariantSuffixes = (value: string) =>
  value
    .replace(/\b(pc port|pc|recompiled|recomp|decompilation|decomp|hd)\b/gi, "")
    .replace(/\bv?\d+(\.\d+)+\b/gi, "")
    .trim();

const pickBetterCatalogItem = (
  current: ExtendedRecompCatalogItem | undefined,
  candidate: ExtendedRecompCatalogItem
) => {
  if (!current) return candidate;
  const candidateScore = candidate.downloads * 10 + candidate.stars;
  const currentScore = current.downloads * 10 + current.stars;
  return candidateScore > currentScore ? candidate : current;
};

export const buildRecompMatchIndex = (
  items: ExtendedRecompCatalogItem[]
): RecompFolderMatchIndex => {
  const byExactId = new Map<string, ExtendedRecompCatalogItem>();
  const byNormalizedName = new Map<string, ExtendedRecompCatalogItem>();
  const byNormalizedGameTitle = new Map<string, ExtendedRecompCatalogItem>();
  const byStrippedKey = new Map<string, ExtendedRecompCatalogItem>();

  for (const item of items) {
    byExactId.set(item.slug.toLowerCase(), item);
    if (item.id) byExactId.set(item.id.toLowerCase(), item);

    const nameKey = normalizeRecompMatchKey(item.name);
    if (nameKey) {
      byNormalizedName.set(
        nameKey,
        pickBetterCatalogItem(byNormalizedName.get(nameKey), item)
      );
    }

    const gameKey = normalizeRecompMatchKey(item.gameTitle);
    if (gameKey) {
      byNormalizedGameTitle.set(
        gameKey,
        pickBetterCatalogItem(byNormalizedGameTitle.get(gameKey), item)
      );
    }

    for (const raw of [item.name, item.gameTitle]) {
      const strippedKey = normalizeRecompMatchKey(
        stripRecompVariantSuffixes(raw)
      );
      if (strippedKey) {
        byStrippedKey.set(
          strippedKey,
          pickBetterCatalogItem(byStrippedKey.get(strippedKey), item)
        );
      }
    }
  }

  return {
    byExactId,
    byNormalizedName,
    byNormalizedGameTitle,
    byStrippedKey,
  };
};

export const matchRecompCatalogEntry = (
  folderName: string,
  hints: RecompFolderMetadataHints,
  index: RecompFolderMatchIndex
): ExtendedRecompCatalogItem | null => {
  for (const idCandidate of [...hints.ids, folderName]) {
    const trimmed = idCandidate.trim().toLowerCase();
    if (!trimmed) continue;
    const hit = index.byExactId.get(trimmed);
    if (hit) return hit;
  }

  const executableKeys = (hints.executables ?? [])
    .map((entry) => normalizeRecompMatchKey(entry.replace(/\.exe$/i, "")))
    .filter((key) => key.length >= 4);

  if (executableKeys.length > 0) {
    let bestSlugMatch: ExtendedRecompCatalogItem | null = null;
    for (const [slugKey, item] of index.byExactId) {
      const normalizedSlug = normalizeRecompMatchKey(slugKey);
      if (
        normalizedSlug.length >= 4 &&
        executableKeys.some(
          (exeKey) =>
            exeKey === normalizedSlug || exeKey.includes(normalizedSlug)
        )
      ) {
        bestSlugMatch = pickBetterCatalogItem(bestSlugMatch ?? undefined, item);
      }
    }
    if (bestSlugMatch) return bestSlugMatch;
  }

  const nameCandidates = [...hints.names, folderName];
  for (const candidate of nameCandidates) {
    const key = normalizeRecompMatchKey(candidate);
    if (!key) continue;
    const hit =
      index.byNormalizedName.get(key) ?? index.byNormalizedGameTitle.get(key);
    if (hit) return hit;
  }

  for (const candidate of nameCandidates) {
    const strippedKey = normalizeRecompMatchKey(
      stripRecompVariantSuffixes(candidate)
    );
    if (!strippedKey) continue;
    const hit = index.byStrippedKey.get(strippedKey);
    if (hit) return hit;
  }

  return null;
};
