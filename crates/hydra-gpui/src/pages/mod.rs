//! Pages, one module per route.

pub mod achievements;
pub mod bilan; // Dev-OS fork
pub mod catalogue;
pub mod cleanup; // Dev-OS fork
pub mod downloads;
pub mod home;
pub mod home_data;
pub mod leaderboards;
pub mod mods; // Dev-OS fork
pub mod notifications;
pub(crate) mod notifications_data;
pub mod performance; // Dev-OS fork
pub mod profile;
pub mod recompilation;
// Dev-OS fork: the RecompLauncher catalog
pub mod catalogue_recomp;
pub mod home_finish;
pub mod home_recomp;
pub mod home_resume;
pub mod home_updates;
pub mod recomp_adopt;
pub mod recomp_catalog;
pub mod recomp_shelf;
pub mod recomp_withdrawn;
pub mod recomp_words;
pub mod settings;
pub mod shop;
