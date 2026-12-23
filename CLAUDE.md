# Hydra Neo 5 (Dev-OS fork)

Fork of `hydralauncher/hydra` Neo 5: a Rust backend with a GPUI CE UI (one Cargo workspace), plus `web/` (Vite + React, Hydra in the browser). The fork adds RecompLauncher's PC-port catalog, its own name and look (Marelle: plum + citron, Gabarito + Onest) and a Big Picture tuned for handhelds (ROG Xbox Ally X).

The Electron 4.x app is frozen on branch `electron-4.x`. All work happens on `Dev-OS` (`neo5-port` is an older name for the same line). Full build guide: `docs/development.md`.

## Commands

On Windows, load the build environment first in each PowerShell session: `. tools/env-windows.ps1` (vcpkg, FFmpeg, dav1d, LLVM). Without it, `dav1d-sys` fails because `pkg-config` is not found.

- `cargo run -p hydra-gpui`: run the app (`target/debug/hydra`). `cargo run -p hydra-gpui --features console` keeps a console for the logs; `-- --path <route>` opens a route, `-- --hidden` runs without a window.
- `cargo check --workspace`: type-check everything (about 4 min cold).
- `cargo test -p <crate>`: tests (for example `cargo test -p hydra-recomp`).
- `cargo fmt --all --check` and `cargo clippy --locked --workspace --all-targets`: what CI runs.
- `cargo build --workspace` once, so the overlay DLLs sit beside the binary.
- Packaging: `tools/package/package-windows.ps1` (release zip).

`.env` (gitignored, from `.env.example`) holds the API URLs read at compile time; after changing it, `cargo clean -p hydra-core -p hydra-gpui -p hydra-update`.

Commit messages follow Conventional Commits. `VERSION` holds the app version (`5.0.x-devos`).

## Layout

- `crates/hydra-gpui`: the app. `src/shell.rs` is the main window, `src/pages/` the pages, `src/game/` the game page, `src/big_picture/` Big Picture, `src/services/` integrations, `assets/` embedded icons and fonts.
- `crates/hydra-core`, `hydra-db` (LevelDB, imports Electron data), `hydra-store`, `hydra-launch`, `hydra-emulators`, `hydra-capture`, `hydra-gamepad`, `hydra-downloads`, `hydra-torrent`, …: see `docs/development.md`.
- `assets/locales/<lang>/translation.json`: i18n shared with `web/`. Add keys to `en` first.
- Conventions: the UI thread only touches UI state; network, disk and decoding run on workers and come back through `ui_thread::spawn` / `ui_thread::invoke`.

## Fork features

- **Recompilations catalog**: `crates/hydra-recomp` (catalog `recomplauncher.com/pc-catalog.json`, filters, cache, folder matcher, RecompLauncher `library.json` reader). A catalog slug is RecompLauncher's app id; its objectId is `ext_<slug>`. UI: `pages/recomp_catalog.rs`, `pages/recomp_adopt.rs`, `pages/catalogue_recomp.rs`, `pages/home_recomp.rs`, `big_picture/pages/recomp_catalog.rs`, `big_picture/pages/recomp_detail.rs`, `pages/recompilation/marelle_page.rs` (a port's page), `pages/recomp_words.rs` (sizes, dates, genres, badges, shared by both modes). `pages/recomp_shelf.rs` feeds the list of both modes: every port plus the emulators Marelle installs (`hydra-recomp/src/emulators.rs`, release dates from GitHub, cached 6 h), newest first; only the visible rows are drawn, so never cap the list again. A folder linked with « J'ai déjà le jeu » is the player's own (`Marker::linked`): `recompilation::remove` only forgets it, while `uninstall` also deletes the files the app itself put there. Upstream has its own « Select folder » for its ports; catalog ports (`ext_…`) keep ours and never ask Hydra's API.
- **Big Picture**: tabs « Jeux PC » / « Jeux Émulation », emulators page, bottom bar, catalogue side panel, offline cache (`services/offline_cache.rs`).
- **ROG Ally**: M1/M2 back buttons and the quit combo (`hydra-capture/src/screenshot_input/ally_back_buttons.rs`, `quit_combo.rs`, `windows/ally.rs`), the Xbox button opening Hydra (`screenshots/ally_xbox.rs`), and their settings (`pages/settings/ally_*.rs`).
- **Look and name (Marelle)**: the app is shown as « Marelle ». `hydra-i18n/src/brand.rs` renames Hydra in the texts at run time (Hydra Cloud and the account keep their name); the exe, install folder, AppId and data folders keep « Hydra Neo » so updates and data carry on. Palette, fonts and shared tiles are in `crates/hydra-gpui/src/marelle.rs`: plum grounds (#1b1120, panels #281a2e), citron accent (#e8f15b, text on it #1b1120), peach for emulation, lilac for recomps, coral for danger; Gabarito for titles, Onest for text. `marelle::map` turns upstream's greys and teals into the palette, so upstream colours can stay as they are. Shapes: square cells with 11-14px corners, and a dome for what is active; no pills. Fork files: `sidebar_rail.rs`, `titlebar_marelle.rs`, `pages/home_marelle.rs`, `pages/home_path.rs`, `big_picture/pages/home/court.rs`, `big_picture/layout/battery.rs`, `big_picture/components/filter_panel.rs` and `catalogue_tile.rs` (the side panel and the covers of the three Big Picture catalogues). Marelle's layout of an upstream page stands in its own file beside it, hooked at the top of the upstream render and off with a CSS theme. Main window: `game/marelle.rs`, `library/marelle.rs`, `pages/{achievements,catalogue,downloads,leaderboards,notifications,profile}/marelle.rs`, `pages/catalogue/grid.rs`, `pages/settings/look.rs`, `pages/settings/emulator_detail/marelle.rs`. Big Picture: `pages/{game,downloads,game_achievements}/marelle.rs`, `pages/home/shelves.rs`, `pages/library/shelf.rs`, `pages/profile/{figures,lower}.rs`, `pages/settings/side.rs`, `pages/settings/emulation/{face,detail_face}.rs`. Both: `emulator_face.rs`, `downloads_face.rs`. The rail and the new home step aside when a custom CSS theme is on. In Big Picture, focus outlines use `theme::ring()` (citron). `theme::BRAND_TEAL` / `theme::cyan()` are citron despite their names. Never reintroduce RecompLauncher's navy + cyan.
- Others: FPS counter in the overlay, HowLongToBeat search, run as admin, diagnostics settings, library list + details view.

## Fork hygiene

- Put fork-only code in its own files or crates (`hydra-recomp`, the files above), and mark hooks in upstream files with a `// Dev-OS fork` comment, so upstream merges stay small.
- Merging upstream: `git fetch hydralauncher`, then `git merge hydralauncher/main` (last merged: `d9644fd5b`). Next on upstream's side is `2364b9bd7`, download sources matched on the computer: it needs `GET /catalogue/titles`, which Hydra's server answered with 404 on 2026-12-22; until it answers 200, merging it leaves every download source pending. If Git reports hundreds of add/add conflicts, upstream rewrote its history again (it did after 5.0.2, purging `hydra-save-stats`) and Git found a wrong merge base: abort, then merge against the real base, the last upstream commit already merged. Preview with `git merge-tree --write-tree --merge-base=<base> HEAD hydralauncher/main`; apply with `git read-tree -m -u <base> HEAD hydralauncher/main`, `git merge-index -o git-merge-one-file -a`, and write the upstream hash to `.git/MERGE_HEAD`.
- Keep Electron leftovers out of the repo (`native/`, `out/`, `hydra-native/`, `ludusavi/` were moved to `../electron-leftovers/`).
