//! Every integration test of qm-service, as one program: `cargo test -p qm-service --test suite`.
//! Run one area with a filter: `cargo test -p qm-service --test suite launch::`.
//!
//! One file per area. Shared fixtures and helpers are in `support`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

mod assets;
mod compat;
mod diagnostics;
mod engine;
mod fixes;
mod game_folder;
mod github;
mod install;
mod languages;
mod launch;
mod load_order;
mod map_preview;
mod migrate;
mod modpacks;
mod mods;
mod patch_tools;
mod patches;
mod profiles;
mod saves;
mod settings;
mod setup;
mod sprite_lineup;
mod stacking;
mod startup;
mod studio;
mod templates;
mod updates;
mod vehicle_view;
