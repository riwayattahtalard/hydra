//! Dev-OS fork: what a game's executable started. Unreal games often come
//! as a small starter (`Game.exe`) that runs the game itself
//! (`Game\Binaries\Win64\Game-Win64-Shipping.exe`). Hydra tracks the
//! starter; closing it alone left the game running, no longer tracked, so
//! its screenshots and a second « Close » were refused.

use std::path::{Path, PathBuf};

use crate::processes::ProcessInfo;

/// The processes started by `roots`, at any depth, whose executable is in
/// the folder of the root they come from. A browser or a store the game
/// opened is elsewhere, and stays.
pub fn of(list: &[ProcessInfo], roots: &[u32]) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    for root in roots {
        let Some(folder) = list
            .iter()
            .find(|process| process.pid == *root)
            .and_then(|process| Path::new(process.exe.as_deref()?).parent())
            .map(lower)
        else {
            continue;
        };
        let mut parents = vec![*root];
        while let Some(parent) = parents.pop() {
            for process in list {
                if process.parent_pid != Some(parent)
                    || roots.contains(&process.pid)
                    || found.contains(&process.pid)
                {
                    continue;
                }
                let inside = process
                    .exe
                    .as_deref()
                    .is_some_and(|exe| lower(Path::new(exe)).starts_with(&folder));
                if inside {
                    found.push(process.pid);
                    parents.push(process.pid);
                }
            }
        }
    }
    found
}

fn lower(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn process(pid: u32, parent_pid: u32, exe: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid: Some(parent_pid),
            exe: Some(exe.into()),
            ..ProcessInfo::default()
        }
    }

    #[test]
    fn the_game_an_unreal_starter_runs_is_closed_with_it() {
        let list = [
            process(1, 0, r"C:\Hydra\Hydra Neo.exe"),
            process(10, 1, r"C:\Games\Duskfade\Duskfade.exe"),
            process(
                11,
                10,
                r"c:\games\duskfade\Duskfade\Binaries\Win64\Duskfade-Win64-Shipping.exe",
            ),
            process(12, 11, r"C:\Games\Duskfade\Engine\CrashReportClient.exe"),
        ];
        assert_eq!(of(&list, &[10]), [11, 12]);
    }

    #[test]
    fn nothing_outside_the_game_is_closed() {
        let list = [
            process(10, 1, r"C:\Games\Duskfade\Duskfade.exe"),
            process(11, 10, r"C:\Program Files\Browser\browser.exe"),
            process(12, 10, r"C:\Games\Duskfade 2\Duskfade.exe"),
            // in the folder, but started by something else
            process(13, 1, r"C:\Games\Duskfade\unins000.exe"),
        ];
        assert!(of(&list, &[10]).is_empty());
        assert!(of(&list, &[99]).is_empty());
    }

    #[test]
    fn processes_that_name_each_other_end_the_search() {
        let list = [
            process(10, 11, r"C:\Games\A\a.exe"),
            process(11, 10, r"C:\Games\A\b.exe"),
        ];
        assert_eq!(of(&list, &[10]), [11]);
    }
}
