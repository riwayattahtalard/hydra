import axios from "axios";
import fs from "node:fs";
import path from "node:path";

import {
  getRecompFeatureIds,
  hasRecompUpdate,
  isRecentlyAddedRecomp,
  matchAssetPattern,
  RECOMP_STATUSES,
  toExtendedRecompilationObjectId,
} from "@shared";
import type {
  ExtendedRecompCatalogItem,
  ExtendedRecompCatalogQuery,
  ExtendedRecompCatalogResponse,
  ExtendedRecompOrigin,
  RecompCatalogCount,
  RecompCatalogStatus,
  RecompilationDetails,
  RecompilationOs,
  RecompilationReadme,
  RecompilationRelease,
  RecompilationReleaseAsset,
  RecompilationReleases,
  RecompLauncherManifest,
} from "@types";
import { recompilationInstallsSublevel } from "@main/level";
import { appVersion } from "@main/constants";
import { logger } from "../logger";
import { SystemPath } from "../system-path";
import { readInstallMarker } from "@main/events/recompilation/recompilation-paths";
import {
  extractMarkdownDownloadAssets,
  mergeRawCatalogPayloads,
  resolveCatalogMediaUrl,
  resolveRepoSource,
  sanitizeCatalogSlug,
} from "./recomp-catalog-sources";

const CATALOG_URL = "https://recomplauncher.com/pc-catalog.json";
const WEB_CATALOG_URL = "https://recomplauncher.com/pc-catalog-web.json";
const CATALOG_TTL_MS = 60 * 60_000; // 1 hour
const RELEASES_TTL_MS = 6 * 60 * 60_000; // 6 hours
const REQUEST_TIMEOUT_MS = 20_000;

const IGNORED_ASSET_REGEX =
  /(debug|symbols|\.pdb|source|\.sha256|\.sig|\.asc|\.blockmap)$/i;
const INSTALLABLE_EXT_REGEX =
  /\.(zip|7z|rar|tar\.gz|tar\.xz|tar\.zst|tgz|appimage|dmg|exe)$/i;

interface RawOrigin {
  id?: string;
  name?: string;
}

interface RawCatalogApp {
  id?: string;
  name?: string;
  game?: string;
  origin?: string;
  repo?: string;
  version?: string;
  tag?: string;
  released?: string;
  released_at?: string;
  size?: string;
  downloads?: number;
  stars?: number;
  blurb?: string;
  adds?: string;
  description?: string;
  needs?: string;
  credits?: string;
  author?: string;
  icon?: string;
  cover?: string;
  hero?: string;
  hero_4k?: string;
  logo?: string;
  systems?: string[];
  assets?: Partial<Record<string, string>>;
  files?: Partial<Record<string, { name?: string; sha256?: string | null }>>;
  tags?: string[];
  features?: string[];
  license?: string;
  handheld?: { ok?: boolean; devices?: string[]; n?: number } | null;
  title_id?: string;
  achievements_folder?: string;
  genre?: string;
  added?: string;
  multiplayer?: string;
  soon?: boolean;
  archived?: boolean;
  status?: string;
  status_note?: string;
  games?: { id?: string; name?: string; cover?: string }[];
  about?: {
    summary?: string;
    platforms?: string[];
    rating?: number;
  };
}

interface RawCatalogPayload {
  updated?: string;
  origins?: RawOrigin[];
  apps?: RawCatalogApp[];
}

interface CatalogCacheMeta {
  etag?: string | null;
  lastModified?: string | null;
  fetchedAt?: number;
}

interface CachedCatalog {
  items: ExtendedRecompCatalogItem[];
  bySlug: Map<string, ExtendedRecompCatalogItem>;
  origins: ExtendedRecompOrigin[];
  updatedAt: string | null;
  fetchedAt: number;
  offline: boolean;
}

interface GitHubReleaseAsset {
  name: string;
  size: number;
  download_count: number;
  browser_download_url: string;
}

interface GitHubRelease {
  tag_name: string;
  name: string | null;
  body: string | null;
  published_at: string | null;
  html_url: string;
  prerelease: boolean;
  draft: boolean;
  assets: GitHubReleaseAsset[];
}

const getCachePaths = () => {
  const dir = path.join(SystemPath.getPath("userData"), "recomp-catalog");
  return {
    dir,
    catalogFile: path.join(dir, "pc-catalog-v2.json"),
    metaFile: path.join(dir, "pc-catalog-v2.meta.json"),
  };
};

const sanitizeSlug = sanitizeCatalogSlug;

const normalizeSystems = (systems?: string[]): RecompilationOs[] => {
  const valid = new Set<RecompilationOs>(["windows", "linux", "macos"]);
  if (!Array.isArray(systems)) return [];
  return systems.filter((item): item is RecompilationOs =>
    valid.has(item as RecompilationOs)
  );
};

const parseCatalogPayload = (
  raw: RawCatalogPayload,
  fetchedAt: number,
  offline: boolean
): CachedCatalog => {
  const origins: ExtendedRecompOrigin[] = (raw.origins ?? [])
    .filter((o): o is { id: string; name: string } => Boolean(o.id && o.name))
    .map((o) => ({ id: o.id, name: o.name, count: 0 }));

  const originMap = new Map(origins.map((o) => [o.id, o.name]));
  const items: ExtendedRecompCatalogItem[] = [];
  const bySlug = new Map<string, ExtendedRecompCatalogItem>();

  for (const app of raw.apps ?? []) {
    if (!app.id || !app.name || !app.repo) continue;
    const slug = sanitizeSlug(app.id);
    if (!slug || bySlug.has(slug)) continue;

    const systems = normalizeSystems(app.systems);
    const origin = app.origin ?? null;
    const item: ExtendedRecompCatalogItem = {
      id: app.id,
      slug,
      objectId: toExtendedRecompilationObjectId(slug),
      name: app.name,
      gameTitle: app.game || app.name,
      origin,
      originName: origin
        ? (originMap.get(origin) ?? origin.toUpperCase())
        : null,
      repo: app.repo,
      version: app.version || app.tag?.replace(/^v/i, "") || "latest",
      tag: app.tag ?? null,
      releasedAt: app.released_at || app.released || "",
      sizeLabel: app.size ?? null,
      downloads: Number(app.downloads ?? 0),
      stars: Number(app.stars ?? 0),
      blurb: app.blurb || app.about?.summary || app.description || null,
      needs: app.needs || null,
      author: app.author || app.repo.split("/")[0] || "Unknown",
      iconUrl: resolveCatalogMediaUrl(app.icon),
      coverUrl: resolveCatalogMediaUrl(app.cover),
      heroUrl: resolveCatalogMediaUrl(app.hero_4k || app.hero),
      logoUrl: resolveCatalogMediaUrl(app.logo),
      systems,
      assets: {
        ...(app.assets?.windows ? { windows: app.assets.windows } : {}),
        ...(app.assets?.linux ? { linux: app.assets.linux } : {}),
        ...(app.assets?.macos ? { macos: app.assets.macos } : {}),
      },
      files: app.files
        ? {
            ...(app.files.windows ? { windows: app.files.windows } : {}),
            ...(app.files.linux ? { linux: app.files.linux } : {}),
            ...(app.files.macos ? { macos: app.files.macos } : {}),
          }
        : undefined,
      tags: Array.isArray(app.tags) ? app.tags : [],
      features: Array.isArray(app.features) ? app.features : [],
      license: app.license ?? null,
      handheld: app.handheld
        ? {
            ok: Boolean(app.handheld.ok),
            devices: Array.isArray(app.handheld.devices)
              ? app.handheld.devices
              : [],
            n: Number(app.handheld.n ?? 0),
          }
        : null,
      titleId: app.title_id ?? null,
      achievementsFolder: app.achievements_folder ?? null,
      genre: app.genre && app.genre !== "other" ? app.genre : null,
      addedAt: app.added ?? "",
      multiplayer: app.multiplayer || null,
      status: resolveStatus(app),
      statusNote: app.status_note || null,
      featureIds: getRecompFeatureIds(
        Array.isArray(app.features) ? app.features : []
      ),
      games: (Array.isArray(app.games) ? app.games : [])
        .filter((game): game is { id: string; name: string; cover?: string } =>
          Boolean(game?.id && game?.name)
        )
        .map((game) => ({
          id: game.id,
          name: game.name,
          coverUrl: resolveCatalogMediaUrl(game.cover),
        })),
    };

    items.push(item);
    bySlug.set(slug, item);
  }

  return {
    items,
    bySlug,
    origins,
    updatedAt: raw.updated ?? null,
    fetchedAt,
    offline,
  };
};

function resolveStatus(app: RawCatalogApp): RecompCatalogStatus | null {
  if (app.soon) return "soon";
  if (app.archived) return "archived";
  return RECOMP_STATUSES.find((status) => status === app.status) ?? null;
}

const toCounts = (counts: Map<string, number>): RecompCatalogCount[] =>
  [...counts.entries()]
    .map(([id, count]) => ({ id, count }))
    .sort((a, b) => b.count - a.count || a.id.localeCompare(b.id));

const inferAssetOs = (fileName: string): RecompilationOs | null => {
  const lower = fileName.toLowerCase();
  if (/(win32|win64|windows|msvc|\.exe$)/i.test(lower)) return "windows";
  if (/(linux|appimage|ubuntu|x86_64-unknown-linux)/i.test(lower)) {
    return "linux";
  }
  if (/(macos|darwin|osx|apple|\.dmg$)/i.test(lower)) return "macos";
  return null;
};

const inferAssetArch = (fileName: string): string | null => {
  const lower = fileName.toLowerCase();
  if (/(arm64|aarch64)/i.test(lower)) return "arm64";
  if (/(x64|x86_64|amd64|win64)/i.test(lower)) return "x64";
  if (/(x86|win32|i686)/i.test(lower)) return "x86";
  return null;
};

const isUsableAsset = (fileName: string) =>
  !IGNORED_ASSET_REGEX.test(fileName) && INSTALLABLE_EXT_REGEX.test(fileName);

const readJsonFile = async <T>(filePath: string): Promise<T | null> => {
  try {
    const raw = await fs.promises.readFile(filePath, "utf-8");
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
};

const writeJsonFile = async (filePath: string, data: unknown) => {
  await fs.promises.mkdir(path.dirname(filePath), { recursive: true });
  const temp = `${filePath}.tmp`;
  await fs.promises.writeFile(temp, JSON.stringify(data), "utf-8");
  await fs.promises.rename(temp, filePath);
};

class RecompCatalogService {
  private memoryCatalog: CachedCatalog | null = null;
  private inflightCatalog: Promise<CachedCatalog> | null = null;
  private readonly releaseCache = new Map<
    string,
    { fetchedAt: number; releases: RecompilationReleases }
  >();
  private readonly readmeCache = new Map<
    string,
    { fetchedAt: number; readme: RecompilationReadme }
  >();

  public async getCatalog(forceRefresh = false): Promise<CachedCatalog> {
    if (
      !forceRefresh &&
      this.memoryCatalog &&
      Date.now() - this.memoryCatalog.fetchedAt < CATALOG_TTL_MS
    ) {
      return this.memoryCatalog;
    }

    if (this.inflightCatalog) return this.inflightCatalog;

    this.inflightCatalog = this.loadOrFetchCatalog(forceRefresh).finally(() => {
      this.inflightCatalog = null;
    });
    return this.inflightCatalog;
  }

  private async loadOrFetchCatalog(
    forceRefresh: boolean
  ): Promise<CachedCatalog> {
    const { catalogFile, metaFile } = getCachePaths();
    const [diskRaw, meta] = await Promise.all([
      readJsonFile<RawCatalogPayload>(catalogFile),
      readJsonFile<CatalogCacheMeta>(metaFile),
    ]);

    if (
      !forceRefresh &&
      diskRaw &&
      meta?.fetchedAt &&
      Date.now() - meta.fetchedAt < CATALOG_TTL_MS
    ) {
      const parsed = parseCatalogPayload(diskRaw, meta.fetchedAt, false);
      this.memoryCatalog = parsed;
      return parsed;
    }

    try {
      const baseHeaders: Record<string, string> = {
        "User-Agent": `Hydra Launcher v${appVersion}`,
      };
      const conditionalHeaders: Record<string, string> = { ...baseHeaders };
      if (diskRaw && meta?.etag)
        conditionalHeaders["If-None-Match"] = meta.etag;
      if (diskRaw && meta?.lastModified) {
        conditionalHeaders["If-Modified-Since"] = meta.lastModified;
      }

      const [primaryResult, webResult] = await Promise.allSettled([
        axios.get<RawCatalogPayload>(CATALOG_URL, {
          headers: conditionalHeaders,
          timeout: REQUEST_TIMEOUT_MS,
          validateStatus: (status) => status === 200 || status === 304,
        }),
        axios.get<RawCatalogPayload>(WEB_CATALOG_URL, {
          headers: baseHeaders,
          timeout: REQUEST_TIMEOUT_MS,
          validateStatus: (status) => status === 200,
        }),
      ]);

      const now = Date.now();
      const primaryRes =
        primaryResult.status === "fulfilled" ? primaryResult.value : null;
      const webData =
        webResult.status === "fulfilled" ? webResult.value.data : null;

      if (!primaryRes && !webData) {
        throw primaryResult.status === "rejected"
          ? primaryResult.reason
          : new Error("Failed to fetch extended recomp catalogs");
      }

      if (primaryRes?.status === 304 && diskRaw && !webData) {
        await writeJsonFile(metaFile, { ...meta, fetchedAt: now }).catch(
          () => {}
        );
        const parsed = parseCatalogPayload(diskRaw, now, false);
        this.memoryCatalog = parsed;
        return parsed;
      }

      const primaryData =
        primaryRes?.status === 200 ? primaryRes.data : diskRaw;
      const mergedRaw = mergeRawCatalogPayloads(primaryData, webData);

      const nextMeta: CatalogCacheMeta = {
        etag:
          (primaryRes?.headers.etag as string | undefined) ??
          meta?.etag ??
          null,
        lastModified:
          (primaryRes?.headers["last-modified"] as string | undefined) ??
          meta?.lastModified ??
          null,
        fetchedAt: now,
      };
      await Promise.all([
        writeJsonFile(catalogFile, mergedRaw),
        writeJsonFile(metaFile, nextMeta),
      ]).catch((error) =>
        logger.warn("Failed to cache extended recomp catalog", error)
      );

      const parsed = parseCatalogPayload(mergedRaw, now, false);
      this.memoryCatalog = parsed;
      return parsed;
    } catch (error) {
      logger.warn("Failed to refresh extended recomp catalog", error);
      if (diskRaw) {
        const parsed = parseCatalogPayload(
          diskRaw,
          meta?.fetchedAt ?? Date.now(),
          true
        );
        this.memoryCatalog = parsed;
        return parsed;
      }
      return {
        items: [],
        bySlug: new Map(),
        origins: [],
        updatedAt: null,
        fetchedAt: Date.now(),
        offline: true,
      };
    }
  }

  private async getInstalledSlugsMap() {
    const map = new Map<string, { version: string | null; adopted: boolean }>();
    for await (const [
      slug,
      directory,
    ] of recompilationInstallsSublevel.iterator()) {
      const marker = await readInstallMarker(directory);
      if (marker?.slug === slug) {
        map.set(slug, {
          version: marker.version ?? null,
          adopted: Boolean(marker.adopted),
        });
      }
    }
    return map;
  }

  public async queryCatalog(
    query: ExtendedRecompCatalogQuery = {},
    forceRefresh = false
  ): Promise<ExtendedRecompCatalogResponse> {
    const [catalog, installedMap] = await Promise.all([
      this.getCatalog(forceRefresh),
      this.getInstalledSlugsMap(),
    ]);

    const search = query.search?.trim().toLowerCase() ?? "";
    const origin = query.origin && query.origin !== "all" ? query.origin : null;
    const os = query.os && query.os !== "all" ? query.os : null;
    const handheldOnly = Boolean(query.handheldOnly);
    const installedOnly = Boolean(query.installedOnly);
    const genre = query.genre && query.genre !== "all" ? query.genre : null;
    const feature = query.feature ?? null;
    const hasUpdate = (item: ExtendedRecompCatalogItem) => {
      const install = installedMap.get(item.slug);
      return Boolean(install && hasRecompUpdate(install.version, item.version));
    };

    const baseFiltered = catalog.items.filter((item) => {
      if (os && !item.systems.includes(os)) return false;
      if (handheldOnly && !item.handheld?.ok) return false;
      if (installedOnly && !installedMap.has(item.slug)) return false;
      if (genre && item.genre !== genre) return false;
      if (feature && !item.featureIds.includes(feature)) return false;
      if (
        query.achievementsOnly &&
        !item.achievementsFolder &&
        !item.featureIds.includes("achievements")
      ) {
        return false;
      }
      if (query.multiplayerOnly && !item.multiplayer) return false;
      if (query.updatesOnly && !hasUpdate(item)) return false;
      if (query.hideUpcoming && item.status === "soon") return false;
      if (search) {
        const haystack = [
          item.name,
          item.gameTitle,
          item.author,
          item.repo,
          item.originName ?? "",
          ...item.tags,
        ]
          .join(" ")
          .toLowerCase();
        if (!haystack.includes(search)) return false;
      }
      return true;
    });

    const originCounts = new Map<string, number>();
    const genreCounts = new Map<string, number>();
    const featureCounts = new Map<string, number>();
    let newCount = 0;
    for (const item of baseFiltered) {
      const key = item.origin || "other";
      originCounts.set(key, (originCounts.get(key) ?? 0) + 1);
      if (item.genre) {
        genreCounts.set(item.genre, (genreCounts.get(item.genre) ?? 0) + 1);
      }
      for (const id of item.featureIds) {
        featureCounts.set(id, (featureCounts.get(id) ?? 0) + 1);
      }
      if (isRecentlyAddedRecomp(item.addedAt)) newCount += 1;
    }

    const originsWithCounts: ExtendedRecompOrigin[] = catalog.origins
      .map((entry) => ({
        ...entry,
        count: originCounts.get(entry.id) ?? 0,
      }))
      .filter((entry) => entry.count > 0 || entry.id === origin)
      .sort((a, b) => {
        if (a.id === "other" && b.id !== "other") return 1;
        if (b.id === "other" && a.id !== "other") return -1;
        return b.count - a.count || a.name.localeCompare(b.name);
      });

    let filtered = origin
      ? baseFiltered.filter((item) => (item.origin || "other") === origin)
      : baseFiltered;

    const sortBy = query.sortBy ?? "popular";
    filtered = [...filtered].sort((a, b) => {
      const aInstalled = installedMap.has(a.slug) ? 1 : 0;
      const bInstalled = installedMap.has(b.slug) ? 1 : 0;
      if (installedOnly && aInstalled !== bInstalled) {
        return bInstalled - aInstalled;
      }
      if (sortBy === "stars") return b.stars - a.stars;
      if (sortBy === "recent") {
        return b.releasedAt.localeCompare(a.releasedAt);
      }
      if (sortBy === "added") {
        return b.addedAt.localeCompare(a.addedAt) || b.downloads - a.downloads;
      }
      if (sortBy === "name") return a.name.localeCompare(b.name);
      return b.downloads - a.downloads;
    });

    const total = filtered.length;
    const offset = Math.max(0, query.offset ?? 0);
    const limit = Math.min(200, Math.max(1, query.limit ?? 60));

    const items = filtered.slice(offset, offset + limit).map((item) => {
      const install = installedMap.get(item.slug);
      return {
        ...item,
        installed: Boolean(install),
        installedVersion: install?.version ?? null,
        adopted: install?.adopted ?? false,
        updateAvailable: hasUpdate(item),
      };
    });

    return {
      items,
      total,
      allCount: baseFiltered.length,
      origins: originsWithCounts,
      genres: toCounts(genreCounts),
      features: toCounts(featureCounts),
      newCount,
      updatedAt: catalog.updatedAt,
      offline: catalog.offline,
    };
  }

  public async findBySlug(slug: string) {
    const catalog = await this.getCatalog();
    return catalog.bySlug.get(slug.toLowerCase()) ?? null;
  }

  public async getDetails(slug: string): Promise<RecompilationDetails | null> {
    const item = await this.findBySlug(slug);
    if (!item) return null;

    const latestTag = item.tag || `v${item.version}`;
    const source = resolveRepoSource(item.repo);
    return {
      slug: item.slug,
      name: item.name,
      author: item.author,
      iconUrl: item.iconUrl,
      version: item.version,
      source: "extended",
      origin: item.origin,
      originName: item.originName,
      blurb: item.blurb,
      tags: item.tags,
      features: item.features,
      handheld: item.handheld,
      sizeLabel: item.sizeLabel,
      titleId: item.titleId,
      achievementsFolder: item.achievementsFolder,
      status: item.status,
      statusNote: item.statusNote,
      packGames: item.games,
      coverImageUrl: item.coverUrl,
      heroImageUrl: item.heroUrl,
      logoImageUrl: item.logoUrl,
      tested: {
        level: item.handheld?.ok ? "gold" : "untested",
        testedVersion: item.handheld?.ok ? item.version : null,
        isLatestTested: Boolean(item.handheld?.ok),
        features: item.handheld?.ok
          ? [{ key: "controllerBigPicture", status: "works" }]
          : [],
      },
      repository: {
        fullName: source.repoPath,
        url: `${source.baseUrl}/${source.repoPath}`,
        defaultBranch: "main",
      },
      versionName: item.version,
      releasedAt: item.releasedAt,
      releaseUrl: `${source.htmlReleaseTagBaseUrl}/${encodeURIComponent(latestTag)}`,
      downloadCount: item.downloads,
      stars: item.stars,
      license: item.license,
      systems: item.systems,
      romRequirement: item.needs,
      assetCount: Object.keys(item.assets).length,
      reviewCount: 0,
      averageScore: null,
      lastSyncedAt: new Date().toISOString(),
      game: {
        shop: "launchbox",
        objectId: item.objectId,
        title: item.gameTitle,
        platform: item.originName,
        iconUrl: item.iconUrl,
        coverImageUrl: item.coverUrl,
        libraryImageUrl: item.coverUrl,
        libraryHeroImageUrl: item.heroUrl,
        logoImageUrl: item.logoUrl,
      },
    };
  }

  public async getReleases(slug: string): Promise<RecompilationReleases> {
    const item = await this.findBySlug(slug);
    if (!item) return { releases: [] };

    const cached = this.releaseCache.get(item.slug);
    if (cached && Date.now() - cached.fetchedAt < RELEASES_TTL_MS) {
      return cached.releases;
    }

    const source = resolveRepoSource(item.repo);

    try {
      const headers: Record<string, string> = {
        "User-Agent": `Hydra Launcher v${appVersion}`,
        ...(source.provider === "github"
          ? { Accept: "application/vnd.github+json" }
          : {}),
      };
      const params =
        source.provider === "github" ? { per_page: 15 } : { limit: 15 };

      const { data } = await axios.get<unknown[]>(source.releasesApiUrl, {
        params,
        timeout: REQUEST_TIMEOUT_MS,
        headers,
      });

      const rawList = Array.isArray(data) ? data : [];
      let releases: RecompilationRelease[];

      if (source.provider === "gitlab") {
        releases = rawList.map((entry, index) => {
          const r = entry as {
            tag_name?: string;
            name?: string | null;
            description?: string | null;
            released_at?: string | null;
            _links?: { self?: string };
            assets?: {
              links?: Array<{ name?: string; url?: string }>;
            };
          };
          const tag = r.tag_name ?? `v${item.version}`;
          const version = tag.replace(/^v/i, "") || tag;
          const rawAssets: GitHubReleaseAsset[] = (r.assets?.links ?? [])
            .filter((l): l is { name: string; url: string } =>
              Boolean(l.name && l.url)
            )
            .map((l) => ({
              name: l.name,
              size: 0,
              download_count: 0,
              browser_download_url: l.url,
            }));
          const mappedAssets = this.mapGitHubAssets(
            item,
            rawAssets,
            index === 0
          );
          return {
            tag,
            version,
            name: r.name || tag,
            notesMarkdown: r.description ?? null,
            publishedAt: r.released_at ?? item.releasedAt,
            url:
              r._links?.self ??
              `${source.htmlReleaseTagBaseUrl}/${encodeURIComponent(tag)}`,
            isLatest: index === 0,
            assets:
              mappedAssets.length > 0
                ? mappedAssets
                : extractMarkdownDownloadAssets(r.description),
          };
        });
      } else {
        const stableReleases = (rawList as GitHubRelease[]).filter(
          (release) => !release.draft
        );

        releases = stableReleases.map((release, index) => {
          const isLatest = index === 0;
          const mappedAssets = this.mapGitHubAssets(
            item,
            release.assets ?? [],
            isLatest
          );
          const fallbackMdAssets =
            mappedAssets.length > 0
              ? mappedAssets
              : extractMarkdownDownloadAssets(release.body);
          const version =
            release.tag_name.replace(/^v/i, "") || release.tag_name;

          return {
            tag: release.tag_name,
            version,
            name: release.name || release.tag_name,
            notesMarkdown: release.body ?? null,
            publishedAt: release.published_at ?? item.releasedAt,
            url: release.html_url,
            isLatest,
            assets: fallbackMdAssets,
          };
        });
      }

      const payload = { releases };
      this.releaseCache.set(item.slug, {
        fetchedAt: Date.now(),
        releases: payload,
      });
      return payload;
    } catch (error) {
      logger.warn(`Releases fallback for ${item.repo}`, error);
      return { releases: this.buildFallbackReleases(item) };
    }
  }

  private mapGitHubAssets(
    item: ExtendedRecompCatalogItem,
    rawAssets: GitHubReleaseAsset[],
    isLatest: boolean
  ): RecompilationReleaseAsset[] {
    const targetsByOs = new Map<RecompilationOs, GitHubReleaseAsset>();

    for (const os of ["windows", "linux", "macos"] as const) {
      const pattern = item.assets[os];
      if (pattern) {
        const matched = rawAssets.find((asset) =>
          matchAssetPattern(pattern, asset.name)
        );
        if (matched) {
          targetsByOs.set(os, matched);
          continue;
        }
      }

      const fallback = rawAssets.find(
        (asset) => isUsableAsset(asset.name) && inferAssetOs(asset.name) === os
      );
      if (fallback) targetsByOs.set(os, fallback);
    }

    const mapped: RecompilationReleaseAsset[] = [];
    for (const asset of rawAssets) {
      const os =
        (["windows", "linux", "macos"] as const).find(
          (candidate) => targetsByOs.get(candidate)?.name === asset.name
        ) ?? inferAssetOs(asset.name);
      if (!os) continue;

      const isTarget = targetsByOs.get(os)?.name === asset.name;
      const expectedSha =
        isLatest && isTarget ? (item.files?.[os]?.sha256 ?? null) : null;

      mapped.push({
        name: asset.name,
        size: asset.size,
        downloadCount: asset.download_count,
        url: asset.browser_download_url,
        sha256: expectedSha,
        os,
        arch: inferAssetArch(asset.name),
        isInstallTarget: isTarget,
      });
    }

    return mapped;
  }

  private buildFallbackReleases(
    item: ExtendedRecompCatalogItem
  ): RecompilationRelease[] {
    if (!item.tag || !item.files) return [];

    const source = resolveRepoSource(item.repo);
    const assets: RecompilationReleaseAsset[] = [];
    for (const os of ["windows", "linux", "macos"] as const) {
      const file = item.files[os];
      if (!file?.name) continue;
      assets.push({
        name: file.name,
        size: 0,
        downloadCount: item.downloads,
        url: `${source.baseUrl}/${source.repoPath}/releases/download/${encodeURIComponent(item.tag)}/${encodeURIComponent(file.name)}`,
        sha256: file.sha256 ?? null,
        os,
        arch: inferAssetArch(file.name),
        isInstallTarget: true,
      });
    }

    if (assets.length === 0) return [];
    return [
      {
        tag: item.tag,
        version: item.version,
        name: item.tag,
        notesMarkdown: item.blurb,
        publishedAt: item.releasedAt,
        url: `${source.htmlReleaseTagBaseUrl}/${encodeURIComponent(item.tag)}`,
        isLatest: true,
        assets,
      },
    ];
  }

  public async getReadme(slug: string): Promise<RecompilationReadme | null> {
    const item = await this.findBySlug(slug);
    if (!item) return null;

    const cached = this.readmeCache.get(item.slug);
    if (cached && Date.now() - cached.fetchedAt < RELEASES_TTL_MS) {
      return cached.readme;
    }

    const source = resolveRepoSource(item.repo);
    for (const branch of ["main", "master"]) {
      try {
        const { data } = await axios.get<string>(source.rawReadmeUrls(branch), {
          timeout: 10_000,
          responseType: "text",
          headers: { "User-Agent": `Hydra Launcher v${appVersion}` },
        });
        if (typeof data === "string" && data.trim().length > 0) {
          const readme: RecompilationReadme = {
            repository: item.repo,
            defaultBranch: branch,
            markdown: data,
            translatedTo: null,
            sha: "",
            lastSyncedAt: new Date().toISOString(),
          };
          this.readmeCache.set(item.slug, {
            fetchedAt: Date.now(),
            readme,
          });
          return readme;
        }
      } catch {
        continue;
      }
    }

    const lines = [
      `# ${item.name}`,
      item.blurb ? `\n${item.blurb}\n` : "",
      item.features.length
        ? `\n## Features\n${item.features.map((f) => `- ${f}`).join("\n")}\n`
        : "",
      item.needs ? `\n## Requirements\n- ${item.needs}\n` : "",
    ];
    return {
      repository: item.repo,
      defaultBranch: "main",
      markdown: lines.filter(Boolean).join("\n"),
      translatedTo: null,
      sha: "",
      lastSyncedAt: new Date().toISOString(),
    };
  }
}

export const readRecompLauncherManifest = async (
  directory: string
): Promise<RecompLauncherManifest | null> => {
  return readJsonFile<RecompLauncherManifest>(
    path.join(directory, "recomplauncher.json")
  );
};

export {
  doesExecutableMatchManifestProgram,
  expandManifestPlaceholder,
  listManifestPrograms,
  resolveManifestProgram,
} from "./recomp-catalog-sources";

export const recompCatalogService = new RecompCatalogService();
