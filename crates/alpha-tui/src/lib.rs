#![allow(
    unknown_lints,
    clippy::collapsible_match,
    clippy::manual_checked_ops,
    clippy::unnecessary_sort_by,
    clippy::useless_conversion
)]

//! Presentation layer for alpha (terminal UI + offline replay export).
//!
//! This crate holds the `tui` and `video_export` modules that were extracted
//! out of the monolithic root `alpha` crate so they compile as a separate
//! rustc unit. The application core it builds on (server, agent, provider,
//! auth, session, tool, config, ...) lives in `alpha-app-core` and is
//! re-exported here via `pub use alpha_app_core::*`, so every existing
//! `crate::<module>` path (e.g. `crate::config`, `crate::server`) keeps
//! resolving unchanged across the tui code. The root `alpha` crate (cli + bin)
//! re-exports this crate via `pub use alpha_tui::*`.

// Application core: re-export every `alpha-app-core` module (which itself
// re-exports `alpha-base`) so `crate::<module>` paths resolve here exactly as
// they did before the split.
pub use alpha_app_core::*;

// Presentation layer (kept in this crate).
pub mod swarm_compose;
pub mod tui;
pub mod video_export;
