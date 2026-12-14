import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import type {
  AdoptRecompilationInput,
  Game,
  RecompilationActionResult,
  RecompLauncherLibraryScanItem,
} from "@types";
import { isExtendedRecompilationObjectId } from "@shared";
import {
  gamesSublevel,
  levelKeys,
  recompilationInstallsSublevel,
} from "@main/level";
import {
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

const SHOP = "launchbox";

export const ensureRecompilationLibraryEntry = async (options: {
  objectId: string;
  slug: string;
  title: string;
  iconUrl?: string | null;
  heroImageUrl?: string | null;
  logoImageUrl?: string | null;
  platform?: string | null;
  executablePath?: string | null;
}) => {
  const key = levelKeys.game(SHOP, options.objectId);
  const existing = await gamesSublevel.get(key).catch(() => undefined);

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
    input.platform ?? extendedDetails?.game.platform ?? "PC Recompilation";
  const gameTitle = extendedDetails?.game.title ?? portName;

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
      : manifest?.start?.args,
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
  if (executablePath !== undefined) {
    if (executablePath === null) {
      nextExec = null;
    } else {
      const resolved = path.resolve(executablePath);
      const relative = path.relative(savedDir, resolved);
      if (relative.startsWith("..") || path.isAbsolute(relative)) {
        return { ok: false, reason: "executable_outside_folder" };
      }
      const stat = await fs.promises.stat(resolved).catch(() => null);
      if (!stat?.isFile()) return { ok: false, reason: "no_executable" };
      nextExec = resolved;
    }
  }

  const nextMarker: InstallMarker = {
    ...marker,
    executablePath: nextExec,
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
  return { ok: true };
};

const getDefaultRecompLauncherDirs = () => {
  const home = os.homedir();
  const candidates: string[] = [];

  if (process.platform === "win32") {
    const localAppData =
      process.env.LOCALAPPDATA ?? path.join(home, "AppData", "Local");
    const appData =
      process.env.APPDATA ?? path.join(home, "AppData", "Roaming");
    candidates.push(
      path.join(localAppData, "RecompLauncher", "games"),
      path.join(localAppData, "com.recomplauncher.app", "games"),
      path.join(appData, "RecompLauncher", "games"),
      path.join(home, "Games", "RecompLauncher")
    );
  } else if (process.platform === "darwin") {
    candidates.push(
      path.join(
        home,
        "Library",
        "Application Support",
        "com.recomplauncher.app",
        "games"
      ),
      path.join(
        home,
        "Library",
        "Application Support",
        "RecompLauncher",
        "games"
      )
    );
  } else {
    const xdgData =
      process.env.XDG_DATA_HOME ?? path.join(home, ".local", "share");
    candidates.push(
      path.join(xdgData, "com.recomplauncher.app", "games"),
      path.join(xdgData, "RecompLauncher", "games"),
      path.join(home, "Games", "RecompLauncher")
    );
  }

  return candidates;
};

const normalizeMatchKey = (value: string) =>
  value.toLowerCase().replace(/[^a-z0-9]/g, "");

export const scanRecompLauncherInstalls = async (
  customFolder?: string | null
): Promise<RecompLauncherLibraryScanItem[]> => {
  const dirsToScan = customFolder
    ? [path.resolve(customFolder)]
    : getDefaultRecompLauncherDirs();

  const catalog = await recompCatalogService.getCatalog();
  const byExactId = new Map(
    catalog.items.map((item) => [item.slug.toLowerCase(), item])
  );
  const byNormalizedName = new Map(
    catalog.items.map((item) => [normalizeMatchKey(item.name), item])
  );

  const results: RecompLauncherLibraryScanItem[] = [];
  const seenFolders = new Set<string>();

  for (const baseDir of dirsToScan) {
    const entries = await fs.promises
      .readdir(baseDir, { withFileTypes: true })
      .catch(() => []);

    for (const entry of entries) {
      if (!entry.isDirectory()) continue;
      const folderPath = path.join(baseDir, entry.name);
      if (seenFolders.has(folderPath)) continue;

      const folderLower = entry.name.toLowerCase();
      const matched =
        byExactId.get(folderLower) ??
        byNormalizedName.get(normalizeMatchKey(entry.name)) ??
        null;
      if (!matched) continue;

      const manifest = await readRecompLauncherManifest(folderPath);
      const override =
        resolveManifestProgram(manifest) ??
        getRecompilationExecutableOverride(matched.slug);
      const executablePath = await findRecompilationExecutable(
        folderPath,
        matched.name,
        override
      ).catch(() => null);
      if (!executablePath) continue;

      seenFolders.add(folderPath);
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
        version: existingMarker?.version ?? matched.version,
        iconUrl: matched.iconUrl,
        alreadyInstalled: existingMarker?.slug === matched.slug,
      });
    }
  }

  return results;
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
