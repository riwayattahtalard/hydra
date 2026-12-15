import assert from "node:assert/strict";
import { test } from "node:test";

import {
  getRecompFeatureIds,
  hasRecompUpdate,
  isRecentlyAddedRecomp,
} from "./recomp-catalog-filters.js";

test("free-text catalog features map to stable filters", () => {
  assert.deepEqual(
    getRecompFeatureIds([
      "Widescreen up to 32:9",
      "Up to 4K resolution",
      "60 fps",
      "Keyboard and mouse",
      "Save states and rewind",
    ]),
    [
      "widescreen",
      "highResolution",
      "highFramerate",
      "keyboardMouse",
      "saveStates",
    ]
  );
  assert.deepEqual(getRecompFeatureIds(["Mod support", "HD texture packs"]), [
    "mods",
    "hdTextures",
  ]);
  assert.deepEqual(getRecompFeatureIds([]), []);
});

test("an update shows only when versions really differ", () => {
  assert.equal(hasRecompUpdate("v1.2.0", "1.2.0"), false);
  assert.equal(hasRecompUpdate("1.1.0", "1.2.0"), true);
  assert.equal(hasRecompUpdate(null, "1.2.0"), false);
  assert.equal(hasRecompUpdate("1.0", "latest"), false);
});

test("recently added means within 30 days", () => {
  const now = Date.parse("2026-12-15");
  assert.equal(isRecentlyAddedRecomp("2026-12-01", now), true);
  assert.equal(isRecentlyAddedRecomp("2026-10-01", now), false);
  assert.equal(isRecentlyAddedRecomp("", now), false);
});
