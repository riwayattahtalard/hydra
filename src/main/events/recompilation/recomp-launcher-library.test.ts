import assert from "node:assert/strict";
import path from "node:path";
import { describe, it } from "node:test";
import { parseRecompLauncherLibrary } from "./recomp-launcher-library.js";

const abs = (...parts: string[]) => path.resolve(path.sep, ...parts);

describe("parseRecompLauncherLibrary", () => {
  it("reads the library folders and the installed games", () => {
    const library = parseRecompLauncherLibrary(
      JSON.stringify({
        format: 3,
        installed: {
          zelda64recomp: {
            id: "zelda64recomp",
            name: "Zelda 64: Recompiled",
            game: "The Legend of Zelda: Majora's Mask",
            path: abs("Recomp Library", "Zelda 64 Recompiled"),
            exe: "Zelda64Recompiled.exe",
            tag: "v1.2.0",
          },
        },
        settings: {
          library_dir: abs("Recomp Library"),
          library_dirs: [abs("Games", "More Recomps"), "relative/ignored"],
        },
      })
    );

    assert.deepEqual(library.libraryDirs, [
      abs("Recomp Library"),
      abs("Games", "More Recomps"),
    ]);
    assert.deepEqual(library.installs, [
      {
        id: "zelda64recomp",
        names: ["Zelda 64: Recompiled", "The Legend of Zelda: Majora's Mask"],
        folderPath: abs("Recomp Library", "Zelda 64 Recompiled"),
        executable: "Zelda64Recompiled.exe",
      },
    ]);
  });

  it("falls back to the map key and skips entries without a usable path", () => {
    const library = parseRecompLauncherLibrary(
      JSON.stringify({
        installed: {
          sonicunleashed: { path: abs("Games", "Unleashed"), exe: null },
          broken: { path: "relative" },
          nothing: null,
        },
      })
    );

    assert.deepEqual(library.installs, [
      {
        id: "sonicunleashed",
        names: [],
        folderPath: abs("Games", "Unleashed"),
        executable: null,
      },
    ]);
  });

  it("returns nothing for an unreadable file", () => {
    assert.deepEqual(parseRecompLauncherLibrary("{oops"), {
      libraryDirs: [],
      installs: [],
    });
  });
});
