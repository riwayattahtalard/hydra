import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  dedupeExistingNormalizedDirectories,
  discoverExternalLauncherDirectories,
  extractEpicManifestInstallLocation,
  extractHeroicInstallPaths,
} from "./external-launcher-directories.js";

test("extractEpicManifestInstallLocation parses valid .item manifest JSON", () => {
  const valid = JSON.stringify({
    AppName: "Fortnite",
    InstallLocation: "D:\\Epic Games\\Fortnite",
  });
  assert.equal(
    extractEpicManifestInstallLocation(valid),
    "D:\\Epic Games\\Fortnite"
  );
  assert.equal(extractEpicManifestInstallLocation("{bad json"), null);
});

test("extractHeroicInstallPaths extracts install_path from array and object formats", () => {
  const legendaryStyle = JSON.stringify({
    game1: { install_path: "/home/user/Games/Heroic/Hades" },
  });
  const gogStyle = JSON.stringify({
    installed: [{ install_path: "/home/user/Games/Heroic/Cyberpunk" }],
  });
  const arrayStyle = JSON.stringify([
    { install_path: "C:\\Games\\Heroic\\Celeste" },
  ]);

  assert.deepEqual(extractHeroicInstallPaths(legendaryStyle), [
    "/home/user/Games/Heroic/Hades",
  ]);
  assert.deepEqual(extractHeroicInstallPaths(gogStyle), [
    "/home/user/Games/Heroic/Cyberpunk",
  ]);
  assert.deepEqual(extractHeroicInstallPaths(arrayStyle), [
    "C:\\Games\\Heroic\\Celeste",
  ]);
});

test("dedupeExistingNormalizedDirectories filters missing dirs and deduplicates case/slash variants", async () => {
  const tmpDir = await fs.promises.mkdtemp(
    path.join(os.tmpdir(), "hydra-ext-launchers-")
  );
  try {
    const dirA = path.join(tmpDir, "MyGame");
    await fs.promises.mkdir(dirA);
    const result = await dedupeExistingNormalizedDirectories([
      dirA,
      `${dirA}/`,
      path.join(tmpDir, "MissingGame"),
    ]);
    assert.deepEqual(result, [dirA]);
  } finally {
    await fs.promises.rm(tmpDir, { recursive: true, force: true });
  }
});

test("discoverExternalLauncherDirectories discovers Epic manifests and Heroic config dirs", async () => {
  const tmpDir = await fs.promises.mkdtemp(
    path.join(os.tmpdir(), "hydra-ext-full-")
  );
  try {
    const epicGameDir = path.join(tmpDir, "EpicInstall");
    const heroicGameDir = path.join(tmpDir, "HeroicInstall");
    await fs.promises.mkdir(epicGameDir);
    await fs.promises.mkdir(heroicGameDir);

    const manifestsDir = path.join(
      tmpDir,
      "ProgramData",
      "Epic",
      "EpicGamesLauncher",
      "Data",
      "Manifests"
    );
    await fs.promises.mkdir(manifestsDir, { recursive: true });
    await fs.promises.writeFile(
      path.join(manifestsDir, "123.item"),
      JSON.stringify({ InstallLocation: epicGameDir }),
      "utf8"
    );

    const appDataDir = path.join(tmpDir, "AppData");
    const heroicDir = path.join(appDataDir, "heroic", "store_cache");
    await fs.promises.mkdir(heroicDir, { recursive: true });
    await fs.promises.writeFile(
      path.join(heroicDir, "installed.json"),
      JSON.stringify([{ install_path: heroicGameDir }]),
      "utf8"
    );

    const discovered = await discoverExternalLauncherDirectories({
      platform: "win32",
      programData: path.join(tmpDir, "ProgramData"),
      appData: appDataDir,
      homeDir: tmpDir,
    });

    assert.ok(discovered.includes(epicGameDir));
    assert.ok(discovered.includes(heroicGameDir));
  } finally {
    await fs.promises.rm(tmpDir, { recursive: true, force: true });
  }
});
