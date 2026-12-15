import os from "node:os";
import path from "node:path";

/** Paths for the target platform: Linux and macOS keep forward slashes. */
const pathsFor = (platform: NodeJS.Platform) =>
  platform === "win32" ? path.win32 : path.posix;

export const retroArchConfigRoots = (
  executablePath: string,
  platform = process.platform,
  homeDir = os.homedir(),
  appData = process.env.APPDATA
): string[] => {
  const paths = pathsFor(platform);
  if (executablePath.includes("org.libretro.RetroArch")) {
    return [
      paths.join(
        homeDir,
        ".var",
        "app",
        "org.libretro.RetroArch",
        "config",
        "retroarch"
      ),
    ];
  }

  const roots = [paths.dirname(executablePath)];
  if (platform === "win32") {
    if (appData) roots.push(paths.join(appData, "RetroArch"));
  } else if (platform === "darwin") {
    roots.push(
      paths.join(homeDir, "Library", "Application Support", "RetroArch")
    );
  } else {
    roots.push(paths.join(homeDir, ".config", "retroarch"));
  }
  return roots;
};

export const retroArchConfigCandidates = (
  executablePath: string,
  platform = process.platform,
  homeDir = os.homedir(),
  appData = process.env.APPDATA
) => {
  const paths = pathsFor(platform);
  return retroArchConfigRoots(
    executablePath,
    platform,
    homeDir,
    appData
  ).flatMap((root) => [
    paths.join(root, "retroarch.cfg"),
    paths.join(root, "config", "retroarch.cfg"),
  ]);
};
