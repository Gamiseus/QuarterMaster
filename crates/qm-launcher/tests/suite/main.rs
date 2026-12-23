//! Every integration test of qm-launcher, as one program: `cargo test -p qm-launcher --test suite`.
//! Run one area with a filter: `cargo test -p qm-launcher --test suite bindings::`.
//!
//! One file per area.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod bindings;
mod installer;
mod logging;
mod navigation;
mod startup;
mod window_state;
