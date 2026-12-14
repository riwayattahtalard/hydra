import test from "node:test";
import assert from "node:assert/strict";
import {
  mergeCustomGameArtworkCandidates,
  normalizeArtworkSearchQuery,
} from "./custom-game-artwork-search.js";

test("normalizeArtworkSearchQuery strips extension and normalizes separators", () => {
  assert.equal(
    normalizeArtworkSearchQuery("The_Witcher-3_NextGen.exe"),
    "The Witcher 3 NextGen"
  );
  assert.equal(normalizeArtworkSearchQuery("   "), "");
});

test("mergeCustomGameArtworkCandidates merges catalogue and recomp hits without duplicates", () => {
  const candidates = mergeCustomGameArtworkCandidates(
    [
      {
        edge: {
          id: "steam:10",
          objectId: "10",
          title: "Halo Infinite",
          shop: "steam",
          genres: [],
          releaseYear: 2021,
          libraryImageUrl: "https://example.com/halo-lib.jpg",
          downloadSources: [],
        },
        assets: {
          objectId: "10",
          shop: "steam",
          title: "Halo Infinite",
          coverImageUrl: "https://example.com/halo-cover.jpg",
          libraryImageUrl: "https://example.com/halo-lib.jpg",
          libraryHeroImageUrl: "https://example.com/halo-hero.jpg",
          logoImageUrl: "https://example.com/halo-logo.png",
          logoPosition: null,
          iconUrl: "https://example.com/halo-icon.png",
          downloadSources: [],
        },
      },
      {
        edge: {
          id: "steam:10",
          objectId: "10",
          title: "Halo Infinite",
          shop: "steam",
          genres: [],
          releaseYear: 2021,
          libraryImageUrl: null,
          downloadSources: [],
        },
        assets: null,
      },
    ],
    [
      {
        slug: "halo-recomp",
        name: "Halo Recomp",
        gameTitle: "Halo Recomp",
        origin: "xbox360",
        originName: "Xbox 360",
        downloads: 100,
        coverUrl: "https://example.com/halo-recomp.jpg",
        heroUrl: "https://example.com/halo-recomp-hero.jpg",
        iconUrl: "https://example.com/halo-recomp-icon.png",
        logoUrl: null,
      },
    ] as never,
    8
  );

  assert.equal(candidates.length, 2);
  assert.equal(candidates[0].badgeLabel, "PC");
  assert.equal(
    candidates[0].coverImageUrl,
    "https://example.com/halo-cover.jpg"
  );
  assert.equal(candidates[1].badgeLabel, "Xbox 360");
  assert.equal(candidates[1].shop, "custom");
});
