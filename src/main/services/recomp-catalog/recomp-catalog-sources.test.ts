import test from "node:test";
import assert from "node:assert/strict";
import {
  doesExecutableMatchManifestProgram,
  expandManifestPlaceholder,
  extractMarkdownDownloadAssets,
  mergeRawCatalogPayloads,
  resolveCatalogMediaUrl,
  resolveManifestProgram,
  resolveRepoSource,
} from "./recomp-catalog-sources.js";

test("resolveCatalogMediaUrl resolves relative /media URLs against recompstore.com", () => {
  assert.equal(
    resolveCatalogMediaUrl("/media/pc-hookshot-cover-1fae90af.jpg"),
    "https://recompstore.com/media/pc-hookshot-cover-1fae90af.jpg"
  );
  assert.equal(
    resolveCatalogMediaUrl("https://recompstore.com/media/existing.jpg"),
    "https://recompstore.com/media/existing.jpg"
  );
  assert.equal(resolveCatalogMediaUrl(""), null);
});

test("mergeRawCatalogPayloads keeps primary items and appends missing web items like Longshot", () => {
  const merged = mergeRawCatalogPayloads(
    {
      origins: [{ id: "n64", name: "Nintendo 64" }],
      apps: [
        {
          id: "heylisten",
          name: "HeyListen",
          repo: "Sacrappy/HeyListen",
          origin: "switch2",
          description: "Rich description",
        },
      ],
    },
    {
      origins: [
        { id: "n64", name: "Nintendo 64" },
        { id: "switch2", name: "Nintendo Switch 2" },
      ],
      apps: [
        {
          id: "heylisten",
          name: "HeyListen",
          repo: "Sacrappy/HeyListen",
          origin: "switch2",
        },
        {
          id: "longshot",
          name: "Longshot",
          repo: "git.magicbean.dev/MagicBeanDev/Longshot",
          origin: "switch2",
          host: "forgejo",
          cover: "/media/pc-hookshot-cover-1fae90af.jpg",
        },
      ],
    }
  );

  assert.equal(merged.origins?.length, 2);
  assert.equal(merged.apps?.length, 2);
  assert.equal(merged.apps?.[0].description, "Rich description");
  assert.equal(merged.apps?.[1].id, "longshot");
  assert.equal(
    merged.apps?.[1].cover,
    "https://recompstore.com/media/pc-hookshot-cover-1fae90af.jpg"
  );
});

test("resolveRepoSource routes Forgejo, GitLab, and GitHub repositories accurately", () => {
  const forgejo = resolveRepoSource(
    "git.magicbean.dev/MagicBeanDev/Longshot",
    "forgejo"
  );
  assert.equal(forgejo.provider, "forgejo");
  assert.equal(
    forgejo.releasesApiUrl,
    "https://git.magicbean.dev/api/v1/repos/MagicBeanDev/Longshot/releases"
  );

  const github = resolveRepoSource("Sacrappy/HeyListen");
  assert.equal(github.provider, "github");
  assert.equal(
    github.releasesApiUrl,
    "https://api.github.com/repos/Sacrappy/HeyListen/releases"
  );

  const gitlab = resolveRepoSource("gitlab.com/team/port");
  assert.equal(gitlab.provider, "gitlab");
  assert.equal(
    gitlab.releasesApiUrl,
    "https://gitlab.com/api/v4/projects/team%2Fport/releases"
  );
});

test("extractMarkdownDownloadAssets parses direct launcher links when Forgejo asset list is empty", () => {
  const md = `
  ### [Download the launcher for Windows](https://longshot.magicbean.dev/download/launcher/nightly/windows)
  ### [Download the launcher for Linux (AppImage)](https://longshot.magicbean.dev/download/launcher/nightly/linux)
  `;
  const assets = extractMarkdownDownloadAssets(md);
  assert.equal(assets.length, 2);
  assert.equal(assets[0].os, "windows");
  assert.equal(assets[0].isInstallTarget, true);
  assert.equal(assets[1].os, "linux");
  assert.equal(assets[1].isInstallTarget, true);
});

test("resolveManifestProgram selects OS binary from array manifest like Longshot and AstroHybrid", () => {
  const longshotManifest = {
    start: {
      program: ["Longshot.exe", "Longshot"],
      args: ["--profile", "{config}/Longshot"],
    },
  };
  assert.equal(
    resolveManifestProgram(longshotManifest, "win32"),
    "Longshot.exe"
  );
  assert.equal(resolveManifestProgram(longshotManifest, "linux"), "Longshot");
  assert.equal(
    doesExecutableMatchManifestProgram(
      "C:/Games/Zelda/Longshot.exe",
      longshotManifest
    ),
    true
  );
  assert.equal(
    doesExecutableMatchManifestProgram(
      "C:/Games/Zelda/_LongshotLauncher/LongshotLauncher-v2.0.0-windows-x64.exe",
      longshotManifest
    ),
    false
  );
  const expanded = expandManifestPlaceholder(
    "{config}/Longshot",
    "C:/Games/Zelda",
    "linux"
  );
  assert.equal(expanded.includes("{config}"), false);
  assert.equal(expanded.endsWith("/Longshot"), true);
});
