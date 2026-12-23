//! Dev-OS fork: copies a closed database to another name.

use std::path::Path;

use crate::local_storage::copy_dir_without_lock;
use crate::{Db, Error, Result};

/// Copies `<dir>/<from>` to `<dir>/<to>` and lets `prepare` change the copy
/// before it gets its name: a crash halfway never leaves a copy that would
/// pass for a finished one. `false` when there is nothing to copy, or `to`
/// already exists.
pub fn duplicate(
    dir: &Path,
    from: &str,
    to: &str,
    prepare: impl FnOnce(&Db) -> Result<()>,
) -> Result<bool> {
    let (source, target) = (dir.join(from), dir.join(to));
    if target.exists() || !source.join("CURRENT").exists() {
        return Ok(false);
    }
    let staging = dir.join(format!("{to}.copying"));
    let _ = std::fs::remove_dir_all(&staging);
    copy_dir_without_lock(&source, &staging)?;
    let db = Db::open(&staging)?;
    prepare(&db)?;
    drop(db);
    std::fs::rename(&staging, &target).map_err(|e| Error(format!("{}: {e}", target.display())))?;
    Ok(true)
}
