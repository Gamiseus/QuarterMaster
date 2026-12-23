//! Every integration test of qm-service, as one program: `cargo test -p qm-service --test suite`.
//! Run one area with a filter: `cargo test -p qm-service --test suite launch::`.
//!
//! One file per area. Shared fixtures and helpers are in `support`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

mod assets;
mod cache;
mod compat;
mod debris;
mod diagnostics;
mod engine;
mod error;
mod extras;
mod fixes;
mod game_folder;
mod github;
mod install;
mod jobs;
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
mod region;
mod release;
mod saves;
mod semantic;
mod settings;
mod setup;
mod sprite_lineup;
mod sprites;
mod stacking;
mod startup;
mod studio;
mod templates;
mod updates;
mod vehicle_view;
mod watch;
mod zip_names;
