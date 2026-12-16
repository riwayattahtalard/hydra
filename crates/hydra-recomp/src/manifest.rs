//! The `recomplauncher.json` a port folder may carry: for a pack, the games
//! it holds and the arguments that start each one.

use std::path::Path;

pub const FILE: &str = "recomplauncher.json";

/// `{config}`, `{local}` and `{install}`/`{data}`/`{cwd}` in an argument.
pub fn expand(value: &str, install: &Path) -> String {
    let config = dirs::config_dir().unwrap_or_default();
    let local = dirs::data_local_dir().unwrap_or_default();
    let install = install.to_string_lossy();
    value
        .replace("{config}", &config.to_string_lossy())
        .replace("{local}", &local.to_string_lossy())
        .replace("{install}", &install)
        .replace("{data}", &install)
        .replace("{cwd}", &install)
}

/// The arguments for one game of a pack, expanded; empty when unknown.
pub fn pack_game_args(install: &Path, game_id: &str) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(install.join(FILE)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    value
        .get("games")
        .and_then(|g| g.as_array())
        .and_then(|games| {
            games
                .iter()
                .find(|g| g.get("id").and_then(|i| i.as_str()) == Some(game_id))
        })
        .and_then(|g| g.get("args"))
        .and_then(|a| a.as_array())
        .map(|args| {
            args.iter()
                .filter_map(|a| a.as_str())
                .map(|a| expand(a, install))
                .collect()
        })
        .unwrap_or_default()
}
