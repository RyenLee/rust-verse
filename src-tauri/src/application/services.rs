//! Application services — use case orchestration grouped by feature.
//!
//! Services coordinate domain logic, external processes (via [`CommandRunner`]),
//! caching (via [`QueryCachePort`]) and notifications (via [`Notifier`]).
//! Commands in `interfaces/commands/` only map parameters and wire ports.

pub mod component;
pub mod histver;
pub mod mirror;
pub mod overrides;
pub mod plugin;
pub mod rustup_mirror;
pub mod settings;
pub mod system;
pub mod target;
pub mod toolchain;
pub mod update;
