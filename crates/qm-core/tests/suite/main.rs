//! Every integration test of qm-core, as one program: `cargo test -p qm-core --test suite`.
//! Run one area with a filter: `cargo test -p qm-core --test suite anchors::`.
//!
//! One file per area. Shared helpers are in `common`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

mod anchors;
mod asset_choices;
mod compat;
mod plan_v2;
mod stacking;
mod zip_mods;
