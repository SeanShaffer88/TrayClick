//! TrayClick core logic: the click engine state machine, the keybind
//! model, click scheduling, and config persistence formatting.
//!
//! This crate is platform-independent so it can be unit-tested anywhere.
//! All Win32 code lives in `main.rs`.
//!
//! The modules below (kept in `src/lib/`) are an internal split of one
//! library; everything public is re-exported here, so the crate's API
//! is a single flat namespace (`trayclick::Config`, `trayclick::Engine`, …).

#[path = "lib/cli.rs"]
mod cli;
#[path = "lib/config.rs"]
mod config;
#[path = "lib/engine.rs"]
mod engine;
#[path = "lib/ico.rs"]
mod ico;
#[path = "lib/input.rs"]
mod input;
#[path = "lib/release.rs"]
mod release;
#[path = "lib/targeting.rs"]
mod targeting;
#[cfg(test)]
#[path = "lib/tests.rs"]
mod tests;
#[path = "lib/values.rs"]
mod values;

pub use cli::*;
pub use config::*;
pub use engine::*;
pub use ico::*;
pub use input::*;
pub use release::*;
pub use targeting::*;
pub use values::*;
