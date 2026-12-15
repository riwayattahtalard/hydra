import type { RecompCatalogStatus, RecompFeatureId } from "@types";

/** Catalog features are free text: each filter matches its wordings. */
const FEATURE_PATTERNS: ReadonlyArray<[RecompFeatureId, RegExp]> = [
  ["widescreen", /wide\s*screen|ultra\s*wide|21:9|32:9|16:9/i],
  ["highResolution", /\b4k\b|\b8k\b|high[- ]res|resolution/i],
  ["highFramerate", /\b(60|120|144|240)\s*fps\b|frame\s*rate|unlocked fps/i],
  ["keyboardMouse", /keyboard|mouse/i],
  ["controller", /controller|gamepad/i],
  ["mods", /\bmods?\b|mod support/i],
  ["hdTextures", /texture/i],
  ["saveStates", /save\s*states?|rewind/i],
  ["achievements", /achievement|trophies/i],
];

export const RECOMP_FEATURE_IDS: readonly RecompFeatureId[] =
  FEATURE_PATTERNS.map(([id]) => id);

export const getRecompFeatureIds = (
  features: readonly string[]
): RecompFeatureId[] =>
  FEATURE_PATTERNS.filter(([, pattern]) =>
    features.some((feature) => pattern.test(feature))
  ).map(([id]) => id);

export const RECOMP_STATUSES: readonly RecompCatalogStatus[] = [
  "soon",
  "archived",
  "complete",
  "ended",
  "paused",
];

export const RECOMP_NEW_WINDOW_MS = 30 * 24 * 60 * 60 * 1000;

export const isRecentlyAddedRecomp = (addedAt: string, now = Date.now()) => {
  const added = Date.parse(addedAt);
  return Number.isFinite(added) && now - added <= RECOMP_NEW_WINDOW_MS;
};

const normalizeVersion = (value: string | null | undefined) =>
  (value ?? "").trim().replace(/^v/i, "").toLowerCase();

/** An installed recomp whose catalog release differs from the installed one. */
export const hasRecompUpdate = (
  installedVersion: string | null | undefined,
  catalogVersion: string
) => {
  const installed = normalizeVersion(installedVersion);
  const latest = normalizeVersion(catalogVersion);
  return (
    Boolean(installed && latest && latest !== "latest") && installed !== latest
  );
};
