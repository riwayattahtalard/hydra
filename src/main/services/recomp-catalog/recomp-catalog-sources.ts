import os from "node:os";
import path from "node:path";
import type {
  RecompLauncherManifest,
  RecompilationOs,
  RecompilationReleaseAsset,
} from "@types";

export const RECOMP_MEDIA_BASE_URL = "https://recompstore.com";

export interface RawOriginEntry {
  id?: string;
  name?: string;
}

export interface RawCatalogAppEntry {
  id?: string;
  name?: string;
  game?: string;
  origin?: string;
  repo?: string;
  host?: string;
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
  about?: {
    summary?: string;
    platforms?: string[];
    rating?: number;
  };
}

export interface RawCatalogPayloadData {
  updated?: string;
  origins?: RawOriginEntry[];
  apps?: RawCatalogAppEntry[];
}

export type RepoProvider = "github" | "forgejo" | "gitlab";

export interface ResolvedRepoSource {
  provider: RepoProvider;
  baseUrl: string;
  repoPath: string;
  releasesApiUrl: string;
  htmlReleaseTagBaseUrl: string;
  rawReadmeUrls: (branch: string) => string;
}

export const sanitizeCatalogSlug = (value: string) =>
  value
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^[^a-z0-9]+|[^a-z0-9]+$/g, "")
    .slice(0, 99);

export const resolveCatalogMediaUrl = (url?: string | null): string | null => {
  if (!url) return null;
  const trimmed = url.trim();
  if (!trimmed) return null;
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  if (trimmed.startsWith("/")) return `${RECOMP_MEDIA_BASE_URL}${trimmed}`;
  return `${RECOMP_MEDIA_BASE_URL}/${trimmed}`;
};

export const normalizeRawCatalogApp = (
  app: RawCatalogAppEntry
): RawCatalogAppEntry => ({
  ...app,
  icon: resolveCatalogMediaUrl(app.icon) ?? undefined,
  cover: resolveCatalogMediaUrl(app.cover) ?? undefined,
  hero: resolveCatalogMediaUrl(app.hero) ?? undefined,
  hero_4k: resolveCatalogMediaUrl(app.hero_4k) ?? undefined,
  logo: resolveCatalogMediaUrl(app.logo) ?? undefined,
});

export const mergeRawCatalogPayloads = (
  primary: RawCatalogPayloadData | null,
  webCatalog: RawCatalogPayloadData | null
): RawCatalogPayloadData => {
  const originMap = new Map<string, RawOriginEntry>();
  for (const origin of [
    ...(primary?.origins ?? []),
    ...(webCatalog?.origins ?? []),
  ]) {
    if (origin.id && origin.name && !originMap.has(origin.id)) {
      originMap.set(origin.id, origin);
    }
  }

  const seenSlugs = new Set<string>();
  const mergedApps: RawCatalogAppEntry[] = [];

  for (const source of [primary?.apps ?? [], webCatalog?.apps ?? []]) {
    for (const rawApp of source) {
      if (!rawApp.id || !rawApp.name || !rawApp.repo) continue;
      const slug = sanitizeCatalogSlug(rawApp.id);
      if (!slug || seenSlugs.has(slug)) continue;
      seenSlugs.add(slug);
      mergedApps.push(normalizeRawCatalogApp(rawApp));
    }
  }

  return {
    updated: primary?.updated || webCatalog?.updated,
    origins: [...originMap.values()],
    apps: mergedApps,
  };
};

export const resolveRepoSource = (
  repo: string,
  hostHint?: string | null
): ResolvedRepoSource => {
  const cleaned = repo
    .trim()
    .replace(/^https?:\/\//i, "")
    .replace(/^\/+|\/+$/g, "");
  const parts = cleaned.split("/").filter(Boolean);

  if (parts.length >= 3 && parts[0].includes(".")) {
    const domain = parts[0].toLowerCase();
    const repoPath = parts.slice(1).join("/");
    if (domain === "gitlab.com" || hostHint === "gitlab") {
      const encoded = encodeURIComponent(repoPath);
      return {
        provider: "gitlab",
        baseUrl: `https://${domain}`,
        repoPath,
        releasesApiUrl: `https://${domain}/api/v4/projects/${encoded}/releases`,
        htmlReleaseTagBaseUrl: `https://${domain}/${repoPath}/-/releases`,
        rawReadmeUrls: (branch) =>
          `https://${domain}/${repoPath}/-/raw/${branch}/README.md`,
      };
    }

    if (domain !== "github.com") {
      return {
        provider: "forgejo",
        baseUrl: `https://${domain}`,
        repoPath,
        releasesApiUrl: `https://${domain}/api/v1/repos/${repoPath}/releases`,
        htmlReleaseTagBaseUrl: `https://${domain}/${repoPath}/releases/tag`,
        rawReadmeUrls: (branch) =>
          `https://${domain}/api/v1/repos/${repoPath}/raw/README.md?ref=${encodeURIComponent(branch)}`,
      };
    }

    return {
      provider: "github",
      baseUrl: "https://github.com",
      repoPath,
      releasesApiUrl: `https://api.github.com/repos/${repoPath}/releases`,
      htmlReleaseTagBaseUrl: `https://github.com/${repoPath}/releases/tag`,
      rawReadmeUrls: (branch) =>
        `https://raw.githubusercontent.com/${repoPath}/${branch}/README.md`,
    };
  }

  if (hostHint === "gitlab") {
    const encoded = encodeURIComponent(cleaned);
    return {
      provider: "gitlab",
      baseUrl: "https://gitlab.com",
      repoPath: cleaned,
      releasesApiUrl: `https://gitlab.com/api/v4/projects/${encoded}/releases`,
      htmlReleaseTagBaseUrl: `https://gitlab.com/${cleaned}/-/releases`,
      rawReadmeUrls: (branch) =>
        `https://gitlab.com/${cleaned}/-/raw/${branch}/README.md`,
    };
  }

  return {
    provider: "github",
    baseUrl: "https://github.com",
    repoPath: cleaned,
    releasesApiUrl: `https://api.github.com/repos/${cleaned}/releases`,
    htmlReleaseTagBaseUrl: `https://github.com/${cleaned}/releases/tag`,
    rawReadmeUrls: (branch) =>
      `https://raw.githubusercontent.com/${cleaned}/${branch}/README.md`,
  };
};

export const extractMarkdownDownloadAssets = (
  markdown: string | null | undefined
): RecompilationReleaseAsset[] => {
  if (!markdown) return [];

  const linkRegex = /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/gi;
  const seenUrls = new Set<string>();
  const assets: RecompilationReleaseAsset[] = [];
  let match: RegExpExecArray | null;

  while ((match = linkRegex.exec(markdown)) !== null) {
    const label = match[1].trim();
    const url = match[2].trim();
    if (seenUrls.has(url)) continue;

    const lower = `${label} ${url}`.toLowerCase();
    const looksLikeDownload =
      /\.(zip|7z|rar|tar\.gz|appimage|dmg|exe)$/i.test(url) ||
      /\/download\//i.test(url);
    if (!looksLikeDownload) continue;

    let os: RecompilationOs | null = null;
    if (/(windows|win64|win32|\.exe)/i.test(lower)) os = "windows";
    else if (/(linux|appimage)/i.test(lower)) os = "linux";
    else if (/(macos|darwin|\.dmg)/i.test(lower)) os = "macos";
    if (!os) continue;

    seenUrls.add(url);
    const urlTail = url.split("/").pop() || "";
    const hasExtension = /\.[a-z0-9]{2,8}$/i.test(urlTail);
    const fallbackName = hasExtension
      ? urlTail
      : os === "windows"
        ? "installer-windows.exe"
        : os === "linux"
          ? "launcher-linux.AppImage"
          : "launcher-macos.dmg";

    assets.push({
      name: fallbackName,
      size: 0,
      downloadCount: 0,
      url,
      sha256: null,
      os,
      arch: "x64",
      isInstallTarget: !assets.some((existing) => existing.os === os),
    });
  }

  return assets;
};

const isWindowsProgramEntry = (entry: string) =>
  /\.(exe|cmd|bat)$/i.test(entry.trim());

export const listManifestPrograms = (
  manifest: RecompLauncherManifest | null
): string[] => {
  const program = manifest?.start?.program;
  if (!program) return [];
  if (typeof program === "string") return [program];
  if (Array.isArray(program)) {
    return program.filter(
      (entry): entry is string => typeof entry === "string"
    );
  }
  return Object.values(program).filter(
    (entry): entry is string => typeof entry === "string"
  );
};

export const doesExecutableMatchManifestProgram = (
  executablePath: string,
  manifest: RecompLauncherManifest | null
): boolean => {
  const programs = listManifestPrograms(manifest);
  if (programs.length === 0) return true;
  const targetBase = path.basename(executablePath).toLowerCase();
  return programs.some(
    (entry) => path.basename(entry.trim()).toLowerCase() === targetBase
  );
};

export const resolveManifestProgram = (
  manifest: RecompLauncherManifest | null,
  platform: NodeJS.Platform = process.platform
): string | null => {
  const program = manifest?.start?.program;
  if (!program) return null;
  if (typeof program === "string") return program;

  if (Array.isArray(program)) {
    const candidates = program
      .filter((entry): entry is string => typeof entry === "string")
      .map((entry) => entry.trim())
      .filter(Boolean);
    if (candidates.length === 0) return null;

    if (platform === "win32") {
      return candidates.find(isWindowsProgramEntry) ?? candidates[0];
    }
    return (
      candidates.find((entry) => !isWindowsProgramEntry(entry)) ?? candidates[0]
    );
  }

  const key =
    platform === "win32"
      ? "windows"
      : platform === "darwin"
        ? "macos"
        : "linux";
  return program[key] ?? program[platform] ?? null;
};

export const expandManifestPlaceholder = (
  value: string,
  installDirectory: string,
  platform: NodeJS.Platform = process.platform
) => {
  if (!/\{(config|local|install|data|cwd)\}/.test(value)) return value;

  // Paths for the target platform: Linux and macOS keep forward slashes.
  const paths = platform === "win32" ? path.win32 : path.posix;
  const home = os.homedir();
  const configDir =
    platform === "win32"
      ? (process.env.APPDATA ?? paths.join(home, "AppData", "Roaming"))
      : platform === "darwin"
        ? paths.join(home, "Library", "Application Support")
        : process.env.XDG_CONFIG_HOME || paths.join(home, ".config");
  const localDir =
    platform === "win32"
      ? (process.env.LOCALAPPDATA ?? paths.join(home, "AppData", "Local"))
      : platform === "darwin"
        ? paths.join(home, "Library", "Application Support")
        : process.env.XDG_DATA_HOME || paths.join(home, ".local", "share");

  const replaced = value
    .replace(/\{config\}/g, configDir)
    .replace(/\{local\}/g, localDir)
    .replace(/\{(install|data|cwd)\}/g, installDirectory);
  return replaced.includes("/") || replaced.includes("\\")
    ? paths.normalize(replaced)
    : replaced;
};
