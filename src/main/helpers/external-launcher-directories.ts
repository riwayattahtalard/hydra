import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export interface ExternalLauncherDiscoveryEnv {
  platform?: NodeJS.Platform;
  programData?: string;
  appData?: string;
  homeDir?: string;
}

const WINDOWS_STATIC_GAME_DIRS = [
  String.raw`C:\GOG Games`,
  String.raw`D:\GOG Games`,
  String.raw`E:\GOG Games`,
  String.raw`C:\XboxGames`,
  String.raw`D:\XboxGames`,
  String.raw`E:\XboxGames`,
  String.raw`C:\Program Files (x86)\GOG Galaxy\Games`,
  String.raw`C:\Program Files\GOG Galaxy\Games`,
];

const directoryExists = async (dirPath: string): Promise<boolean> => {
  try {
    const stats = await fs.promises.stat(dirPath);
    return stats.isDirectory();
  } catch {
    return false;
  }
};

export const extractEpicManifestInstallLocation = (
  rawJson: string
): string | null => {
  try {
    const parsed = JSON.parse(rawJson) as {
      InstallLocation?: unknown;
      bIsApplication?: unknown;
      AppName?: unknown;
    };
    if (typeof parsed.InstallLocation !== "string") return null;
    const trimmed = parsed.InstallLocation.trim();
    return trimmed.length > 0 ? trimmed : null;
  } catch {
    return null;
  }
};

export const extractHeroicInstallPaths = (rawJson: string): string[] => {
  try {
    const parsed = JSON.parse(rawJson) as unknown;
    const results: string[] = [];

    const pushIfPath = (candidate: unknown) => {
      if (typeof candidate === "string" && candidate.trim().length > 0) {
        results.push(candidate.trim());
      }
    };

    if (Array.isArray(parsed)) {
      for (const item of parsed) {
        if (item && typeof item === "object") {
          const record = item as Record<string, unknown>;
          pushIfPath(record.install_path);
          pushIfPath(record.folder_name);
        }
      }
      return results;
    }

    if (parsed && typeof parsed === "object") {
      const record = parsed as Record<string, unknown>;
      for (const key of ["installed", "games", "library"]) {
        if (Array.isArray(record[key])) {
          for (const entry of record[key] as unknown[]) {
            if (entry && typeof entry === "object") {
              const obj = entry as Record<string, unknown>;
              pushIfPath(obj.install_path);
            }
          }
        }
      }
      for (const value of Object.values(record)) {
        if (value && typeof value === "object" && !Array.isArray(value)) {
          const obj = value as Record<string, unknown>;
          pushIfPath(obj.install_path);
        }
      }
    }

    return results;
  } catch {
    return [];
  }
};

export const dedupeExistingNormalizedDirectories = async (
  candidates: string[]
): Promise<string[]> => {
  const seen = new Set<string>();
  const resolved: string[] = [];

  for (const candidate of candidates) {
    const trimmed = candidate.trim();
    if (!trimmed) continue;
    const normalizedKey = trimmed.replace(/[\\/]+$/, "").toLowerCase();
    if (seen.has(normalizedKey)) continue;
    seen.add(normalizedKey);
    if (await directoryExists(trimmed)) {
      resolved.push(trimmed);
    }
  }

  return resolved;
};

export const discoverExternalLauncherDirectories = async (
  env: ExternalLauncherDiscoveryEnv = {}
): Promise<string[]> => {
  const platform = env.platform ?? process.platform;
  const homeDir = env.homeDir ?? os.homedir();
  const candidates: string[] = [];

  if (platform === "win32") {
    candidates.push(...WINDOWS_STATIC_GAME_DIRS);

    const programData =
      env.programData ?? process.env.PROGRAMDATA ?? String.raw`C:\ProgramData`;
    const epicManifestsDir = path.join(
      programData,
      "Epic",
      "EpicGamesLauncher",
      "Data",
      "Manifests"
    );
    const manifestEntries = await fs.promises
      .readdir(epicManifestsDir, { withFileTypes: true })
      .catch(() => [] as fs.Dirent[]);

    for (const entry of manifestEntries) {
      if (!entry.isFile() || !entry.name.toLowerCase().endsWith(".item")) {
        continue;
      }
      const raw = await fs.promises
        .readFile(path.join(epicManifestsDir, entry.name), "utf8")
        .catch(() => null);
      if (!raw) continue;
      const installLocation = extractEpicManifestInstallLocation(raw);
      if (installLocation) candidates.push(installLocation);
    }

    const appData = env.appData ?? process.env.APPDATA ?? "";
    if (appData) {
      const heroicBase = path.join(appData, "heroic");
      const heroicFiles = [
        path.join(heroicBase, "installed.json"),
        path.join(heroicBase, "store_cache", "installed.json"),
        path.join(heroicBase, "gog_store", "installed.json"),
        path.join(heroicBase, "sideload_apps", "library.json"),
      ];
      for (const file of heroicFiles) {
        const raw = await fs.promises.readFile(file, "utf8").catch(() => null);
        if (raw) candidates.push(...extractHeroicInstallPaths(raw));
      }
    }
  } else {
    const heroicBase = path.join(homeDir, ".config", "heroic");
    const heroicFiles = [
      path.join(heroicBase, "installed.json"),
      path.join(heroicBase, "store_cache", "installed.json"),
      path.join(heroicBase, "gog_store", "installed.json"),
      path.join(heroicBase, "sideload_apps", "library.json"),
    ];
    for (const file of heroicFiles) {
      const raw = await fs.promises.readFile(file, "utf8").catch(() => null);
      if (raw) candidates.push(...extractHeroicInstallPaths(raw));
    }
    candidates.push(path.join(homeDir, "Games", "Heroic"));
  }

  return dedupeExistingNormalizedDirectories(candidates);
};
