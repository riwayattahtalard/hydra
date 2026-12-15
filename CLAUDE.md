# Hydra (Dev-OS fork)

Fork of `GameOneDev/hydra` (itself a fork of `hydralauncher/hydra`), with RecompLauncher's PC-port catalog built in, a redesigned UI and a console-style Big Picture mode tuned for handhelds (ROG Xbox Ally X).

## Commands

- `yarn dev`: run the Electron app with hot reload
- `yarn test`: node:test over `src/**/*.test.ts`
- `yarn typecheck`: node + web projects; must stay at zero errors
- `yarn lint`, `yarn format-check`: ESLint and Prettier
- A single test file: `node --import ./scripts/register-ts-node.mjs --test path/to/file.test.ts`

CI (`.github/workflows/lint.yml`) runs test, typecheck, lint and format on PRs and on pushes to `main` and `Dev-OS`. Commit messages follow Conventional Commits (commitlint).

## Layout

- `src/main`: Electron main process. IPC handlers live in `src/main/events/<area>/`, each registered with `registerEvent` and imported from that folder's `index.ts`.
- `src/preload/index.ts`: the `window.electron` bridge. A new IPC needs an entry here and in `src/renderer/src/declaration.d.ts`.
- `src/renderer`: desktop UI (React).
- `src/big-picture`: the separate Big Picture app (its own Vite config, rendered in its own window).
- `src/shared`, `src/types`: code and types used by every process.
- `src/locales/<lang>/translation.json`: i18n. Add new keys to `en` first.

## Recompilations (PC ports)

- Catalog: `src/main/services/recomp-catalog/`, from `recomplauncher.com/pc-catalog.json`. A catalog slug is RecompLauncher's app id, and its objectId is `ext_<slug>`.
- Install, play and session: `src/main/events/recompilation/` (`recompilation-installer.ts`, `recompilation-session.ts`). An installed port is the folder holding `.hydra-recompilation.json` (the install marker), and its path is saved in `recompilationInstallsSublevel`.
- Detecting existing installs (`adopt-recompilation.ts`):
  1. RecompLauncher's own `library.json` (`recomp-launcher-library.ts`), found under `%APPDATA%\com.recomplauncher.app` on Windows, is read first. Its `installed` entries give each game's exact id, folder and exe.
  2. Then the library folders and the usual folders are scanned, matched to the catalog by `recomp-folder-matcher.ts`.
- Every scan decision is logged with the `[recomp-scan]` prefix.
- Launch from the library goes through `src/main/helpers/open-classics-game.ts` and then `launchRecompilationDisc`.

## Big Picture and the gamepad

- Input: `src/big-picture/src/services/gamepad.service.ts` polls `navigator.getGamepads()`. Device layouts are in `helpers/gamepad-layout.ts`.
- On the ROG Ally, the ASUS HID shadow pad (non-standard mapping, vendor `0b05`) is ignored while a standard pad is connected.
- The first poll after the window regains focus only records state, so presses made in a game don't fire in Hydra.
- The diagnostics overlay (`components/common/diagnostics`) shows raw pads, the active pad and any ignored pads.
- Display mode `auto` uses the `getWindowDisplayInfo` IPC: an internal panel means handheld, any other screen means TV.

## Fork hygiene

Keep fork-only code in its own files (`recompilation/`, `recomp-catalog/`, `big-picture/`), and limit edits to upstream files to small hooks so upstream merges stay easy. Use the `merge-upstream-hydra` skill when syncing with upstream.
