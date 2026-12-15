//! Database access — re-export hub for the persistence layer.
//!
//! All implementation code lives in [`persistence`](crate::infrastructure::persistence);
//! this module re-exports its full public surface so existing
//! `crate::infrastructure::db::xxx` paths keep working unchanged.

pub use crate::infrastructure::persistence::*;
