import test from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_GAME_QUIT_SHORTCUT,
  normalizeGameQuitShortcut,
  parseRunningGameKey,
} from "./game-quit-hotkey-helper.js";

test("normalizeGameQuitShortcut falls back to CommandOrControl+Shift+Q", () => {
  assert.equal(normalizeGameQuitShortcut(null), DEFAULT_GAME_QUIT_SHORTCUT);
  assert.equal(normalizeGameQuitShortcut("   "), DEFAULT_GAME_QUIT_SHORTCUT);
  assert.equal(normalizeGameQuitShortcut("Alt+Shift+End"), "Alt+Shift+End");
});

test("parseRunningGameKey parses shop:objectId including colons inside objectId", () => {
  assert.deepEqual(parseRunningGameKey("steam:1091500"), {
    shop: "steam",
    objectId: "1091500",
  });
  assert.deepEqual(parseRunningGameKey("launchbox:recomp:zelda-oot"), {
    shop: "launchbox",
    objectId: "recomp:zelda-oot",
  });
  assert.equal(parseRunningGameKey("invalid"), null);
  assert.equal(parseRunningGameKey(":missing"), null);
});
