//! Application layer — use case orchestration.
//!
//! Coordinates domain services to fulfill business use cases.
//! Depends only on domain/; infrastructure concerns (I/O, Tauri events,
//! process execution) are injected by interfaces/commands/.

pub mod env_check;
pub mod env_var;
pub mod locale;
pub mod persist;
pub mod services;
pub mod task_state;
