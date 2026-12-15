import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import type {
  AdoptRecompilationInput,
  Game,
  RecompilationActionResult,
  RecompLauncherLibraryScanItem,
} from "@types";
import {
  buildRecompMatchIndex,
  matchRecompCatalogEntry,
  RECOMP_METADATA_FILES,
  type RecompFolderMetadataHints,
  SKIPPED_RECOMP_SCAN_FOLDERS,
} from "./recomp-folder-matcher";
import { isExtendedRecompilationObjectId } from "@shared";
import {
  gamesShopAssetsSublevel,
  gamesSublevel,
  levelKeys,
  recompilationInstallsSublevel,
} from "@main/level";
import {
  doesExecutableMatchManifestProgram,
  logger,
  readRecompLauncherManifest,
  recompCatalogService,
  resolveManifestProgram,
  WindowManager,
} from "@main/services";
import { registerEvent } from "../register-event";
import { addRecompilationDisc } from "./recompilation-disc";
import { findRecompilationExecutable } from "./recompilation-executable";
import {
  INSTALL_MARKER_FILE,
  type InstallMarker,
  parseRecompilationRef,
  readInstallMarker,
  saveRecompilationInstallDirectory,
} from "./recompilation-paths";
import { getRecompilationExecutableOverride } from "./recompilation-rom";
import {
  readRecompLauncherLibraries,
  type RecompLauncherKnownInstall,
} from "./recomp-launcher-library";

const SHOP = "launchbox";

export const ensureRecompilationLibraryEntry = async (options: {
  objectId: string;
  slug: string;
  title: string;
  iconUrl?: string | null;
  coverImageUrl?: string | null;
  heroImageUrl?: string | null;
  logoImageUrl?: string | null;
  platform?: string | null;
  executablePath?: string | null;
}) => {
  const key = levelKeys.game(SHOP, options.objectId);
  const existing = await gamesSublevel.get(key).catch(() => undefined);

  if (options.coverImageUrl || options.heroImageUrl || options.iconUrl) {
    const existingAssets = await gamesShopAssetsSublevel
      .get(key)
      .catch(() => undefined);
    await gamesShopAssetsSublevel.put(key, {
      ...existingAssets,
      objectId: options.objectId,
      shop: SHOP,
      title: existing?.title || options.title,
      iconUrl: existingAssets?.iconUrl ?? options.iconUrl ?? null,
      coverImageUrl:
        existingAssets?.coverImageUrl ?? options.coverImageUrl ?? null,
      libraryImageUrl:
        existingAssets?.libraryImageUrl ?? options.coverImageUrl ?? null,
      libraryHeroImageUrl:
        existingAssets?.libraryHeroImageUrl ?? options.heroImageUrl ?? null,
      logoImageUrl:
        existingAssets?.logoImageUrl ?? options.logoImageUrl ?? null,
      logoPosition: existingAssets?.logoPosition ?? null,
      downloadSources: existingAssets?.downloadSources ?? [],
      updatedAt: Date.now(),
    });
  }

  const next: Game = existing
    ? {
        ...existing,
        isDeleted: false,
        title: existing.title || options.title,
        iconUrl: existing.iconUrl ?? options.iconUrl ?? null,
        libraryHeroImageUrl:
          existing.libraryHeroImageUrl ?? options.heroImageUrl ?? null,
        logoImageUrl: existing.logoImageUrl ?? options.logoImageUrl ?? null,
        platform: existing.platform ?? options.platform ?? null,
        executablePath:
          existing.executablePath ?? options.executablePath ?? null,
        addedToLibraryAt: existing.addedToLibraryAt ?? new Date(),
      }
    : {
        title: options.title,
        iconUrl: options.iconUrl ?? null,
        libraryHeroImageUrl: options.heroImageUrl ?? null,
        logoImageUrl: options.logoImageUrl ?? null,
        objectId: options.objectId,
        shop: SHOP,
        remoteId: null,
        isDeleted: false,
        playTimeInMilliseconds: 0,
        lastTimePlayed: null,
        addedToLibraryAt: new Date(),
        platform: options.platform ?? null,
        executablePath: options.executablePath ?? null,
        source: "hydra",
      };

  await gamesSublevel.put(key, next);
  WindowManager.sendToAppWindows("on-library-batch-complete");
  return next;
};

const resolveVersionFromDirectory = async (
  installDirectory: string,
  explicitVersion?: string | null,
  fallbackVersion?: string | null
) => {
  if (explicitVersion?.trim()) return explicitVersion.trim();

  const existingMarker = await readInstallMarker(installDirectory);
  if (existingMarker?.version) return existingMarker.version;

  // RecompLauncher stores version info or uses versioned folder names in some installs
  for (const fileName of ["version.txt", ".version", "VERSION"]) {
    const raw = await fs.promises
      .readFile(path.join(installDirectory, fileName), "utf-8")
      .catch(() => null);
    if (raw?.trim()) return raw.trim().split(/\r?\n/)[0].slice(0, 64);
  }

  return fallbackVersion?.trim() || "adopted";
};

export const adoptRecompilation = async (
  rawInput: unknown
): Promise<RecompilationActionResult> => {
  if (!rawInput || typeof rawInput !== "object") {
    return { ok: false, reason: "invalid_input" };
  }

  const input = rawInput as AdoptRecompilationInput;
  const ref = parseRecompilationRef({
    objectId: input.objectId,
    slug: input.slug,
  });
  if (!ref) return { ok: false, reason: "invalid_port" };

  if (
    typeof input.installDirectory !== "string" ||
    !path.isAbsolute(input.installDirectory)
  ) {
    return { ok: false, reason: "invalid_directory" };
  }

  const installDirectory = path.resolve(input.installDirectory);
  const stats = await fs.promises.stat(installDirectory).catch(() => null);
  if (!stats?.isDirectory()) {
    return { ok: false, reason: "directory_not_found" };
  }

  const extendedDetails = isExtendedRecompilationObjectId(ref.objectId)
    ? await recompCatalogService.getDetails(ref.slug).catch(() => null)
    : null;

  const portName = input.name || extendedDetails?.name || ref.slug;
  const manifest = await readRecompLauncherManifest(installDirectory);
  const manifestProgram = resolveManifestProgram(manifest);
  const override =
    manifestProgram ?? getRecompilationExecutableOverride(ref.slug);

  let executablePath = input.executablePath
    ? path.resolve(input.executablePath)
    : null;

  if (executablePath) {
    const relative = path.relative(installDirectory, executablePath);
    const execStat = await fs.promises.stat(executablePath).catch(() => null);
    if (
      relative.startsWith("..") ||
      path.isAbsolute(relative) ||
      !execStat?.isFile()
    ) {
      executablePath = null;
    }
  }

  if (!executablePath) {
    executablePath = await findRecompilationExecutable(
      installDirectory,
      portName,
      override
    );
  }

  if (!executablePath) {
    return { ok: false, reason: "no_executable" };
  }

  const version = await resolveVersionFromDirectory(
    installDirectory,
    input.version,
    extendedDetails?.version ?? null
  );

  const iconUrl = input.iconUrl ?? extendedDetails?.iconUrl ?? null;
  const heroImageUrl =
    input.heroImageUrl ?? extendedDetails?.game.libraryHeroImageUrl ?? null;
  const logoImageUrl =
    input.logoImageUrl ?? extendedDetails?.game.logoImageUrl ?? null;
  const platform =
    extendedDetails?.origin === "pc"
      ? "PC"
      : (input.platform ??
        extendedDetails?.game.platform ??
        "PC Recompilation");
  const gameTitle = extendedDetails?.game.title ?? portName;

  const exeMatchesManifest = doesExecutableMatchManifestProgram(
    executablePath,
    manifest
  );

  const marker: InstallMarker = {
    slug: ref.slug,
    objectId: ref.objectId,
    version,
    assetName: path.basename(executablePath),
    executablePath,
    installedAt: new Date().toISOString(),
    name: portName,
    iconUrl,
    adopted: true,
    launchArgs: Array.isArray(input.launchArgs)
      ? input.launchArgs.filter((arg) => typeof arg === "string")
      : exeMatchesManifest
        ? manifest?.start?.args
        : undefined,
    gameTitle,
    heroImageUrl,
    logoImageUrl,
    platform,
  };

  try {
    await fs.promises.writeFile(
      path.join(installDirectory, INSTALL_MARKER_FILE),
      JSON.stringify(marker, null, 2),
      "utf-8"
    );
    await saveRecompilationInstallDirectory(ref.slug, installDirectory);
    await ensureRecompilationLibraryEntry({
      objectId: ref.objectId,
      slug: ref.slug,
      title: gameTitle,
      iconUrl,
      coverImageUrl: extendedDetails?.coverImageUrl ?? null,
      heroImageUrl,
      logoImageUrl,
      platform,
      executablePath,
    });
    await addRecompilationDisc(ref, installDirectory, {
      name: portName,
      iconUrl,
    });
    return { ok: true, path: installDirectory };
  } catch (error) {
    logger.error(`Failed to adopt recompilation ${ref.slug}`, error);
    return { ok: false, reason: "adopt_failed" };
  }
};

export const updateRecompilationLaunchConfig = async (rawInput: unknown) => {
  if (!rawInput || typeof rawInput !== "object") {
    return { ok: false, reason: "invalid_input" };
  }
  const { objectId, slug, executablePath, launchArgs } = rawInput as {
    objectId?: unknown;
    slug?: unknown;
    executablePath?: string | null;
    launchArgs?: string[];
  };
  const ref = parseRecompilationRef({ objectId, slug });
  if (!ref) return { ok: false, reason: "invalid_port" };

  const savedDir = await recompilationInstallsSublevel
    .get(ref.slug)
    .catch(() => null);
  if (!savedDir) return { ok: false, reason: "not_installed" };

  const marker = await readInstallMarker(savedDir);
  if (!marker) return { ok: false, reason: "not_installed" };

  let nextExec = marker.executablePath;
  let manualExecutable = marker.manualExecutable;
  if (executablePath !== undefined) {
    if (executablePath === null) {
      nextExec = null;
      manualExecutable = false;
    } else {
      const resolved = path.resolve(executablePath);
      const stat = await fs.promises.stat(resolved).catch(() => null);
      if (!stat?.isFile()) return { ok: false, reason: "no_executable" };
      nextExec = resolved;
      manualExecutable = true;
    }
  }

  const nextMarker: InstallMarker = {
    ...marker,
    executablePath: nextExec,
    manualExecutable,
    ...(launchArgs !== undefined
      ? {
          launchArgs: launchArgs.filter(
            (item): item is string =>
              typeof item === "string" && item.trim().length > 0
          ),
        }
      : {}),
  };

  await fs.promises.writeFile(
    path.join(savedDir, INSTALL_MARKER_FILE),
    JSON.stringify(nextMarker, null, 2),
    "utf-8"
  );

  const gameKey = levelKeys.game(SHOP, ref.objectId);
  const existingGame = await gamesSublevel.get(gameKey).catch(() => undefined);
  if (existingGame) {
    await gamesSublevel.put(gameKey, {
      ...existingGame,
      executablePath: nextExec,
      executablePathUpdatedAt: new Date(),
    });
    WindowManager.sendToAppWindows("on-library-batch-complete");
  }
  return { ok: true };
};

const readConfiguredRecompLauncherDirs = async (
  appDataRoots: string[]
): Promise<string[]> => {
  const discovered: string[] = [];

  for (const root of appDataRoots) {
    for (const fileName of [
      "config.json",
      "settings.json",
      "preferences.json",
    ]) {
      const raw = await fs.promises
        .readFile(path.join(root, fileName), "utf-8")
        .catch(() => null);
      if (!raw) continue;
      try {
        const parsed = JSON.parse(raw) as Record<string, unknown>;
        for (const key of [
          "gamesDir",
          "gamesDirectory",
          "gamesPath",
          "installDir",
          "installDirectory",
          "libraryPath",
          "libraryDir",
        ]) {
          const val = parsed[key];
          if (typeof val === "string" && path.isAbsolute(val)) {
            discovered.push(val);
          }
        }
      } catch {
        // Ignore malformed config files
      }
    }
  }

  return discovered;
};

const getRecompLauncherLocations = () => {
  const home = os.homedir();
  const candidates: string[] = [];
  const configRoots: string[] = [];

  if (process.platform === "win32") {
    const localAppData =
      process.env.LOCALAPPDATA ?? path.join(home, "AppData", "Local");
    const appData =
      process.env.APPDATA ?? path.join(home, "AppData", "Roaming");
    const systemDrive = process.env.SystemDrive || "C:";

    configRoots.push(
      path.join(localAppData, "RecompLauncher"),
      path.join(localAppData, "com.recomplauncher.app"),
      path.join(appData, "RecompLauncher"),
      path.join(appData, "com.recomplauncher.app")
    );

    candidates.push(
      path.join(systemDrive, "Games"),
      path.join(systemDrive, "Games", "RecompLauncher"),
      path.join(systemDrive, "Recomp Library"),
      String.raw`D:\Games`,
      String.raw`D:\Games\RecompLauncher`,
      String.raw`D:\Recomp Library`,
      path.join(home, "Games"),
      path.join(home, "Games", "RecompLauncher"),
      path.join(home, "RecompLauncher"),
      path.join(home, "Recomp Library"),
      path.join(localAppData, "RecompLauncher", "games"),
      path.join(localAppData, "com.recomplauncher.app", "games"),
      path.join(appData, "RecompLauncher", "games")
    );
  } else if (process.platform === "darwin") {
    const appSupport = path.join(home, "Library", "Application Support");
    configRoots.push(
      path.join(appSupport, "com.recomplauncher.app"),
      path.join(appSupport, "RecompLauncher")
    );
    candidates.push(
      path.join(appSupport, "com.recomplauncher.app", "games"),
      path.join(appSupport, "RecompLauncher", "games"),
      path.join(home, "Games", "RecompLauncher"),
      path.join(home, "Games", "Recomp Library"),
      path.join(home, "Games"),
      path.join(home, "Recomp Library")
    );
  } else {
    const xdgData =
      process.env.XDG_DATA_HOME ?? path.join(home, ".local", "share");
    const xdgConfig = process.env.XDG_CONFIG_HOME ?? path.join(home, ".config");
    configRoots.push(
      path.join(xdgData, "com.recomplauncher.app"),
      path.join(xdgData, "RecompLauncher"),
      path.join(xdgConfig, "com.recomplauncher.app"),
      path.join(xdgConfig, "RecompLauncher")
    );
    candidates.push(
      path.join(xdgData, "com.recomplauncher.app", "games"),
      path.join(xdgData, "RecompLauncher", "games"),
      path.join(home, "Games", "RecompLauncher"),
      path.join(home, "Games", "Recomp Library"),
      path.join(home, "Games"),
      path.join(home, "Recomp Library")
    );
  }

  return { candidates, configRoots };
};

/** The games RecompLauncher itself lists in its library.json. */
export const getRecompLauncherKnownInstalls = async () =>
  (await readRecompLauncherLibraries(getRecompLauncherLocations().configRoots))
    .installs;

export const getDefaultRecompLauncherDirs = async (): Promise<string[]> => {
  const { candidates, configRoots } = getRecompLauncherLocations();
  const configured = await readConfiguredRecompLauncherDirs(configRoots);
  const { libraryDirs } = await readRecompLauncherLibraries(configRoots);
  return [
    ...new Set(
      [...libraryDirs, ...configured, ...candidates].map((dir) =>
        path.resolve(dir)
      )
    ),
  ];
};

const collectFolderExecutableHints = async (
  folderPath: string
): Promise<string[]> => {
  const hints: string[] = [];
  const entries = await fs.promises
    .readdir(folderPath, { withFileTypes: true })
    .catch(() => [] as fs.Dirent[]);

  for (const entry of entries) {
    if (entry.isFile() && /\.(exe|appimage|app)$/i.test(entry.name)) {
      hints.push(entry.name);
      continue;
    }
    if (
      entry.isDirectory() &&
      !SKIPPED_RECOMP_SCAN_FOLDERS.has(entry.name.toLowerCase())
    ) {
      hints.push(entry.name);
      const subEntries = await fs.promises
        .readdir(path.join(folderPath, entry.name), { withFileTypes: true })
        .catch(() => [] as fs.Dirent[]);
      for (const sub of subEntries) {
        if (sub.isFile() && /\.(exe|appimage|app)$/i.test(sub.name)) {
          hints.push(sub.name);
        }
      }
    }
  }

  return hints;
};

const readFolderMetadataHints = async (
  folderPath: string
): Promise<RecompFolderMetadataHints> => {
  const ids: string[] = [];
  const names: string[] = [];

  for (const fileName of RECOMP_METADATA_FILES) {
    const raw = await fs.promises
      .readFile(path.join(folderPath, fileName), "utf-8")
      .catch(() => null);
    if (!raw) continue;
    try {
      const parsed = JSON.parse(raw) as Record<string, unknown>;
      for (const idField of ["id", "slug", "appId", "portId"]) {
        if (typeof parsed[idField] === "string") ids.push(parsed[idField]);
      }
      for (const nameField of ["name", "game", "title", "gameTitle"]) {
        if (typeof parsed[nameField] === "string")
          names.push(parsed[nameField]);
      }
    } catch {
      // Ignore invalid JSON metadata
    }
  }

  const executables = await collectFolderExecutableHints(folderPath);
  return { ids, names, executables };
};

export const scanRecompLauncherDirectories = async (
  directories: string[],
  knownInstalls: RecompLauncherKnownInstall[] = []
): Promise<RecompLauncherLibraryScanItem[]> => {
  const dirsToScan = [...new Set(directories.map((dir) => path.resolve(dir)))];
  if (dirsToScan.length === 0 && knownInstalls.length === 0) return [];
  logger.info("[recomp-scan] scanning", {
    dirsToScan,
    knownInstalls: knownInstalls.length,
  });

  const catalog = await recompCatalogService.getCatalog();
  const matchIndex = buildRecompMatchIndex(catalog.items);

  const results: RecompLauncherLibraryScanItem[] = [];
  const seenFolders = new Set<string>();
  const seenSlugs = new Set<string>();

  const inspectCandidateFolder = async (
    folderPath: string,
    folderName: string,
    known?: RecompLauncherKnownInstall
  ) => {
    const normalizedFolder = folderPath.toLowerCase();
    if (seenFolders.has(normalizedFolder)) return;

    const folderMarker = await readInstallMarker(folderPath);
    const hints = await readFolderMetadataHints(folderPath);
    if (known) {
      hints.ids.unshift(known.id);
      hints.names.unshift(...known.names);
    }
    if (folderMarker?.slug) {
      hints.ids.unshift(folderMarker.slug);
    }

    const matched = matchRecompCatalogEntry(folderName, hints, matchIndex);
    if (!matched) {
      logger.info("[recomp-scan] no catalog match", {
        folderPath,
        hints,
      });
      return;
    }
    if (seenSlugs.has(matched.slug)) {
      logger.info("[recomp-scan] slug already found in another folder", {
        folderPath,
        slug: matched.slug,
      });
      return;
    }

    const manifest = await readRecompLauncherManifest(folderPath);
    const override =
      resolveManifestProgram(manifest) ??
      getRecompilationExecutableOverride(matched.slug);
    // `assetName` is the downloaded archive for Hydra installs, not the
    // program, so the marker's executable is only reused when it still exists.
    const markerExecutable =
      folderMarker?.executablePath && fs.existsSync(folderMarker.executablePath)
        ? path.relative(folderPath, folderMarker.executablePath)
        : null;
    const executablePath = await findRecompilationExecutable(
      folderPath,
      matched.name,
      markerExecutable ?? known?.executable ?? override ?? null
    ).catch(() => null);
    if (!executablePath) {
      logger.info("[recomp-scan] matched but no executable", {
        folderPath,
        slug: matched.slug,
        markerExecutable,
        override,
      });
      return;
    }
    logger.info("[recomp-scan] detected", {
      folderPath,
      slug: matched.slug,
      executablePath,
    });

    seenFolders.add(normalizedFolder);
    seenSlugs.add(matched.slug);

    const existingDir = await recompilationInstallsSublevel
      .get(matched.slug)
      .catch(() => null);
    const existingMarker = existingDir
      ? await readInstallMarker(existingDir)
      : null;

    results.push({
      slug: matched.slug,
      objectId: matched.objectId,
      name: matched.name,
      folderPath,
      executablePath,
      version:
        existingMarker?.version ?? folderMarker?.version ?? matched.version,
      iconUrl: matched.iconUrl,
      alreadyInstalled: existingMarker?.slug === matched.slug,
    });
  };

  // RecompLauncher's own list is exact, so it goes before any guessing.
  for (const known of knownInstalls) {
    const folderPath = path.resolve(known.folderPath);
    if (!fs.existsSync(folderPath)) continue;
    await inspectCandidateFolder(folderPath, path.basename(folderPath), known);
  }

  for (const baseDir of dirsToScan) {
    const entries = await fs.promises
      .readdir(baseDir, { withFileTypes: true })
      .catch(() => null);
    if (!entries) continue;

    const resultsBefore = results.length;
    for (const entry of entries) {
      if (!entry.isDirectory()) continue;
      const lowerName = entry.name.toLowerCase();
      if (
        lowerName.startsWith(".") ||
        SKIPPED_RECOMP_SCAN_FOLDERS.has(lowerName)
      ) {
        continue;
      }

      const folderPath = path.join(baseDir, entry.name);
      await inspectCandidateFolder(folderPath, entry.name);
    }

    // `baseDir` itself is only a game folder when the user picked one; a
    // library like C:\Games would otherwise match through its subfolders
    // and claim the slug before the real game folder.
    if (results.length === resultsBefore) {
      await inspectCandidateFolder(baseDir, path.basename(baseDir));
    }
  }

  return results;
};

export const scanRecompLauncherInstalls = async (
  customFolder?: string | null
): Promise<RecompLauncherLibraryScanItem[]> => {
  if (customFolder) {
    return scanRecompLauncherDirectories([path.resolve(customFolder)]);
  }

  return scanRecompLauncherDirectories(
    await getDefaultRecompLauncherDirs(),
    await getRecompLauncherKnownInstalls()
  );
};

registerEvent("adoptRecompilation", (_event, input: unknown) =>
  adoptRecompilation(input)
);

registerEvent("updateRecompilationLaunchConfig", (_event, input: unknown) =>
  updateRecompilationLaunchConfig(input)
);

registerEvent(
  "scanRecompLauncherInstalls",
  (_event, customFolder?: string | null) =>
    scanRecompLauncherInstalls(customFolder)
);
