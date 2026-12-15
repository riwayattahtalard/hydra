export type RecompilationTestedLevel =
  | "platinum"
  | "gold"
  | "silver"
  | "bronze"
  | "untested";

export type RecompilationTestedFeatureKey =
  | "launch"
  | "playtime"
  | "cloudSaves"
  | "controllerBigPicture";

export type RecompilationTestedFeatureStatus =
  | "works"
  | "unsupported"
  | "testing";

export interface RecompilationTested {
  level: RecompilationTestedLevel;
  testedVersion: string | null;
  isLatestTested: boolean;
  features: {
    key: RecompilationTestedFeatureKey;
    status: RecompilationTestedFeatureStatus;
  }[];
}

export interface RecompilationSummary {
  slug: string;
  name: string;
  author: string;
  iconUrl: string | null;
  version: string;
  tested: RecompilationTested;
  source?: "hydra" | "extended";
  origin?: string | null;
  originName?: string | null;
  blurb?: string | null;
  tags?: string[];
  handheld?: {
    ok: boolean;
    devices: string[];
    n: number;
  } | null;
}

export type RecompilationOs = "windows" | "linux" | "macos";

export interface RecompilationDetails extends RecompilationSummary {
  repository: {
    fullName: string;
    url: string;
    defaultBranch: string;
  };
  versionName: string;
  releasedAt: string;
  releaseUrl: string;
  downloadCount: number;
  stars: number;
  license: string | null;
  systems: RecompilationOs[];
  romRequirement: string | null;
  assetCount: number;
  reviewCount: number;
  averageScore: number | null;
  lastSyncedAt: string;
  features?: string[];
  sizeLabel?: string | null;
  titleId?: string | null;
  achievementsFolder?: string | null;
  coverImageUrl?: string | null;
  heroImageUrl?: string | null;
  logoImageUrl?: string | null;
  readmeMarkdown?: string | null;
  status?: RecompCatalogStatus | null;
  statusNote?: string | null;
  packGames?: RecompPackGame[];
  game: {
    shop: "launchbox";
    objectId: string;
    title: string;
    platform: string | null;
    iconUrl: string | null;
    coverImageUrl: string | null;
    libraryImageUrl: string | null;
    libraryHeroImageUrl: string | null;
    logoImageUrl: string | null;
  };
}

export interface RecompilationReadme {
  repository: string;
  defaultBranch: string;
  markdown: string;
  // Language the markdown was translated to, or null for the original.
  translatedTo: string | null;
  sha: string;
  lastSyncedAt: string;
}

export interface RecompilationReleaseAsset {
  name: string;
  size: number;
  downloadCount: number;
  url: string;
  sha256: string | null;
  os: RecompilationOs;
  arch: string | null;
  isInstallTarget: boolean;
}

export interface RecompilationRelease {
  tag: string;
  version: string;
  name: string;
  notesMarkdown: string | null;
  publishedAt: string;
  url: string;
  isLatest: boolean;
  assets: RecompilationReleaseAsset[];
}

export interface RecompilationReleases {
  releases: RecompilationRelease[];
}

export interface RecompilationRef {
  objectId: string;
  slug: string;
  /** For a recomp carrying several games: the one to play. */
  packGameId?: string;
}

export type RecompilationInstallPhase =
  | "downloading"
  | "extracting"
  | "done"
  | "error";

export interface RecompilationInstallProgress {
  slug: string;
  phase: RecompilationInstallPhase;
  loaded?: number;
  total?: number;
  reason?: string;
}

export interface RecompilationInstallState {
  installed: boolean;
  isInstalling: boolean;
  isPreparing?: boolean;
  version: string | null;
  installPath: string | null;
  installParentPath: string;
  executablePath: string | null;
  hasCloudSaves: boolean;
  adopted?: boolean;
  launchArgs?: string[];
}

export interface RecompilationRomMeta {
  path?: {
    arg?: string[];
    env?: Record<string, string>;
    /** The first item names a program in the release, or `{exe}` for the port itself. */
    installer?: string[];
    /** One path, or one per system for ports that keep the file in different places. */
    config?: {
      file: string | Partial<Record<"win32" | "linux", string>>;
      key: string[];
    };
    settings?: Array<{
      file: string | Partial<Record<"win32" | "linux", string>>;
      values: Record<string, string>;
      seedFrom?: string;
    }>;
    online?: {
      enabledEnv: string;
      nameEnv: string;
      nameConfig: {
        file: string | Partial<Record<"win32" | "linux", string>>;
        keys: string[];
      };
      reservedNames: string[];
    };
  };
  once?: boolean;
  /** Runs the installer again after every port update, for ports that rebuild the game per version. */
  prepareOnUpdate?: boolean;
  copyTo?: Partial<Record<"win32" | "linux", string>>;
  imported?: Partial<Record<"win32" | "linux", string[]>>;
  format?: "z64";
  sha1?: string[];
  /** The game is a folder (a PS4 dump) holding these files, not a single ROM file. */
  folder?: string[];
  /** PS4 game IDs (TITLE_ID in sce_sys/param.sfo) the port runs; a folder of another game is refused. */
  titleIds?: string[];
  /** PS4 game versions (APP_VER in sce_sys/param.sfo) the port runs; others get a warning. */
  appVersions?: string[];
  requireAppVersion?: boolean;
  extensions: string[];
}

export type RecompilationRomSource = "library" | "file";

export interface RecompilationRomState {
  handlesRom: boolean;
  source: RecompilationRomSource | null;
  romPath: string | null;
  libraryRomPath: string | null;
  isReady: boolean;
  needsPreparation: boolean;
  isFolder: boolean;
  extensions: string[];
}

export interface RecompilationPrepareStep {
  step?: number;
  steps?: number;
  title?: string;
  percent?: number;
}

export interface RecompilationPrepareProgress extends RecompilationPrepareStep {
  slug: string;
  phase: "running" | "done" | "error";
}

export interface RecompilationActionResult {
  ok: boolean;
  reason?: string;
  warning?: string;
  requiredVersion?: string;
  isUpdate?: boolean;
  /** Set when an update finished and the port started preparing again. */
  preparing?: boolean;
  /** The game folder a picked file resolves to, for the folder ports. */
  path?: string;
}

export interface ExtendedRecompOrigin {
  id: string;
  name: string;
  count: number;
}

/** Where a recomp's project stands, from the catalog. */
export type RecompCatalogStatus =
  | "soon"
  | "archived"
  | "complete"
  | "ended"
  | "paused";

/** Catalog features grouped into stable filters (the raw ones are free text). */
export type RecompFeatureId =
  | "widescreen"
  | "highResolution"
  | "highFramerate"
  | "keyboardMouse"
  | "controller"
  | "mods"
  | "hdTextures"
  | "saveStates"
  | "achievements";

/** One game of a recomp that carries several (a series in one install). */
export interface RecompPackGame {
  id: string;
  name: string;
  coverUrl: string | null;
}

export interface RecompCatalogCount {
  id: string;
  count: number;
}

export interface ExtendedRecompCatalogItem {
  id: string;
  objectId: string;
  slug: string;
  name: string;
  gameTitle: string;
  origin: string | null;
  originName: string | null;
  repo: string;
  version: string;
  tag: string | null;
  releasedAt: string;
  sizeLabel: string | null;
  downloads: number;
  stars: number;
  blurb: string | null;
  needs: string | null;
  author: string;
  iconUrl: string | null;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  systems: RecompilationOs[];
  assets: Partial<Record<RecompilationOs, string>>;
  files?: Partial<
    Record<RecompilationOs, { name?: string; sha256?: string | null }>
  >;
  tags: string[];
  features: string[];
  license: string | null;
  handheld: {
    ok: boolean;
    devices: string[];
    n: number;
  } | null;
  titleId: string | null;
  achievementsFolder: string | null;
  genre: string | null;
  /** When the recomp joined the catalog (YYYY-MM-DD), "" when unknown. */
  addedAt: string;
  /** "local", "online"…; null for single-player only. */
  multiplayer: string | null;
  status: RecompCatalogStatus | null;
  statusNote: string | null;
  featureIds: RecompFeatureId[];
  games: RecompPackGame[];
  installed?: boolean;
  updateAvailable?: boolean;
  installedVersion?: string | null;
  adopted?: boolean;
}

export interface ExtendedRecompCatalogQuery {
  search?: string;
  origin?: string | null;
  os?: RecompilationOs | "all";
  handheldOnly?: boolean;
  installedOnly?: boolean;
  genre?: string | null;
  feature?: RecompFeatureId | null;
  achievementsOnly?: boolean;
  multiplayerOnly?: boolean;
  updatesOnly?: boolean;
  /** Leave out games that are not out yet. */
  hideUpcoming?: boolean;
  sortBy?: "popular" | "stars" | "recent" | "added" | "name";
  limit?: number;
  offset?: number;
}

export interface ExtendedRecompCatalogResponse {
  items: ExtendedRecompCatalogItem[];
  total: number;
  allCount: number;
  origins: ExtendedRecompOrigin[];
  genres: RecompCatalogCount[];
  features: RecompCatalogCount[];
  /** Recomps added to the catalog in the last 30 days. */
  newCount: number;
  updatedAt: string | null;
  offline: boolean;
}

export interface AdoptRecompilationInput {
  objectId: string;
  slug: string;
  installDirectory: string;
  executablePath?: string | null;
  version?: string | null;
  launchArgs?: string[];
  name?: string;
  iconUrl?: string | null;
  heroImageUrl?: string | null;
  logoImageUrl?: string | null;
  platform?: string | null;
}

export interface RecompLauncherLibraryScanItem {
  slug: string;
  objectId: string;
  name: string;
  folderPath: string;
  executablePath: string | null;
  version: string | null;
  iconUrl: string | null;
  alreadyInstalled: boolean;
}

export interface RecompLauncherManifest {
  /** A recomp carrying several games: each adds its `args` when played. */
  games?: { id?: string; name?: string; args?: string[] }[];
  start?: {
    program?: string | string[] | Record<string, string>;
    args?: string[];
    env?: Record<string, string>;
  };
  prepare?: {
    program?: string | string[] | Record<string, string>;
    args?: string[];
  };
}

export interface RecompilationRomSuggestion {
  path: string;
  fileName: string;
  verifiedSha1: boolean;
}

export interface RecompilationUpdateInfo {
  slug: string;
  objectId: string;
  name: string;
  installedVersion: string;
  latestVersion: string;
  folderPath: string;
}

export interface LibraryDuplicateCandidate {
  key: string;
  shop: string;
  objectId: string;
  title: string;
  reason: "same_executable" | "duplicate_classic_title";
  conflictingTitle: string;
}

export interface AppUpdateCheckResult {
  status: "available" | "up-to-date" | "dev" | "error";
  currentVersion: string;
  latestVersion?: string;
  autoInstallAvailable: boolean;
  message?: string;
}

export interface DiagnosticsSummary {
  summaryText: string;
  logsPath: string;
}
