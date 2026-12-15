import fs from "node:fs";
import path from "node:path";

/** A game RecompLauncher installed or adopted, from its library.json. */
export interface RecompLauncherKnownInstall {
  id: string;
  names: string[];
  folderPath: string;
  /** The program to start, relative to `folderPath`. */
  executable: string | null;
}

export interface RecompLauncherLibrary {
  libraryDirs: string[];
  installs: RecompLauncherKnownInstall[];
}

const asRecord = (value: unknown) =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;

const asAbsolutePath = (value: unknown) =>
  typeof value === "string" && path.isAbsolute(value) ? value : null;

/**
 * RecompLauncher keeps what it installed in `library.json` (in its Tauri app
 * data folder): `installed` maps an id to `{ name, game, path, exe }` and
 * `settings.library_dir` / `library_dirs` are where new games go.
 */
export const parseRecompLauncherLibrary = (
  raw: string
): RecompLauncherLibrary => {
  const empty: RecompLauncherLibrary = { libraryDirs: [], installs: [] };
  let parsed: Record<string, unknown> | null;
  try {
    parsed = asRecord(JSON.parse(raw));
  } catch {
    return empty;
  }
  if (!parsed) return empty;

  const settings = asRecord(parsed.settings);
  const libraryDirs = [
    asAbsolutePath(settings?.library_dir),
    ...(Array.isArray(settings?.library_dirs)
      ? settings.library_dirs.map(asAbsolutePath)
      : []),
  ].filter((dir): dir is string => dir !== null);

  const installs: RecompLauncherKnownInstall[] = [];
  for (const [key, value] of Object.entries(asRecord(parsed.installed) ?? {})) {
    const entry = asRecord(value);
    const folderPath = asAbsolutePath(entry?.path);
    if (!entry || !folderPath) continue;

    const id = typeof entry.id === "string" && entry.id ? entry.id : key;
    const names = [entry.name, entry.game].filter(
      (name): name is string => typeof name === "string" && name.length > 0
    );
    const executable =
      typeof entry.exe === "string" && entry.exe ? entry.exe : null;
    installs.push({ id, names, folderPath, executable });
  }

  return { libraryDirs, installs };
};

export const readRecompLauncherLibraries = async (
  appDataRoots: string[]
): Promise<RecompLauncherLibrary> => {
  const merged: RecompLauncherLibrary = { libraryDirs: [], installs: [] };
  for (const root of appDataRoots) {
    const raw = await fs.promises
      .readFile(path.join(root, "library.json"), "utf-8")
      .catch(() => null);
    if (!raw) continue;
    const library = parseRecompLauncherLibrary(raw);
    merged.libraryDirs.push(...library.libraryDirs);
    merged.installs.push(...library.installs);
  }
  return merged;
};
