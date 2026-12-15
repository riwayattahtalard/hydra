import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { ExtendedRecompCatalogItem } from "@types";
import {
  buildRecompMatchIndex,
  matchRecompCatalogEntry,
} from "./recomp-folder-matcher.js";

const makeItem = (
  overrides: Partial<ExtendedRecompCatalogItem>
): ExtendedRecompCatalogItem => ({
  id: "shipwright",
  slug: "shipwright",
  objectId: "recomp-ext:shipwright",
  name: "Ship of Harkinian",
  gameTitle: "The Legend of Zelda: Ocarina of Time",
  origin: "n64",
  originName: "Nintendo 64",
  repo: "HarbourMasters/Shipwright",
  version: "8.0.6",
  tag: "8.0.6",
  releasedAt: "2024-01-01",
  sizeLabel: null,
  downloads: 50000,
  stars: 3000,
  blurb: null,
  needs: null,
  author: "HarbourMasters",
  iconUrl: null,
  coverUrl: null,
  heroUrl: null,
  logoUrl: null,
  systems: ["windows"],
  assets: {},
  tags: [],
  features: [],
  license: null,
  handheld: null,
  titleId: null,
  achievementsFolder: null,
  genre: null,
  addedAt: "",
  multiplayer: null,
  status: null,
  statusNote: null,
  featureIds: [],
  games: [],
  ...overrides,
});

describe("matchRecompCatalogEntry", () => {
  const index = buildRecompMatchIndex([
    makeItem({}),
    makeItem({
      id: "zelda64recomp",
      slug: "zelda64recomp",
      objectId: "recomp-ext:zelda64recomp",
      name: "Zelda 64: Recompiled",
      gameTitle: "The Legend of Zelda: Majora's Mask",
      downloads: 40000,
    }),
  ]);

  it("matches folder named after gameTitle instead of port name", () => {
    const matched = matchRecompCatalogEntry(
      "The Legend of Zelda Ocarina of Time",
      { ids: [], names: [] },
      index
    );
    assert.equal(matched?.slug, "shipwright");
  });

  it("matches metadata id when folder name is custom", () => {
    const matched = matchRecompCatalogEntry(
      "My Custom Zelda Folder",
      { ids: ["zelda64recomp"], names: [] },
      index
    );
    assert.equal(matched?.slug, "zelda64recomp");
  });

  it("matches port name ignoring variant suffixes", () => {
    const matched = matchRecompCatalogEntry(
      "Ship of Harkinian PC v8.0.6",
      { ids: [], names: [] },
      index
    );
    assert.equal(matched?.slug, "shipwright");
  });

  it("prefers matching port slug from nested executable hints when multiple ports share gameTitle", () => {
    const multiIndex = buildRecompMatchIndex([
      makeItem({
        id: "heylisten",
        slug: "heylisten",
        name: "HeyListen",
        gameTitle: "The Legend of Zelda: Ocarina of Time",
        downloads: 160000,
      }),
      makeItem({
        id: "longshot",
        slug: "longshot",
        name: "Longshot",
        gameTitle: "The Legend of Zelda: Ocarina of Time",
        downloads: 120000,
      }),
    ]);

    const matched = matchRecompCatalogEntry(
      "The Legend of Zelda Ocarina of Time",
      {
        ids: [],
        names: [],
        executables: [
          "_LongshotLauncher",
          "LongshotLauncher-v2.0.0-windows-x64.exe",
        ],
      },
      multiIndex
    );
    assert.equal(matched?.slug, "longshot");
  });
});
