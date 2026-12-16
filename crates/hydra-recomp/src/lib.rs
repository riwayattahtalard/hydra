//! Dev-OS fork: RecompLauncher's PC-port catalog ("recompilations").
//!
//! Port of the Electron 4.x fork (`src/main/services/recomp-catalog`,
//! `src/shared/recomp-catalog-filters.ts`). Kept in its own crate so upstream
//! Neo merges stay easy.
//!
//! - [`model`]: raw `pc-catalog.json` types, parsing and merge.
//! - [`filters`]: feature buckets, status, "new" and "update available".
//! - [`query`]: filters, counts, sort and paging for the catalog page.
//! - [`fetch`]: download with disk cache and offline fallback.

pub mod fetch;
pub mod filters;
pub mod model;
pub mod query;

#[cfg(test)]
mod tests;
