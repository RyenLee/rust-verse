//! Table definitions shared by all persistence submodules.

use redb::TableDefinition;

// ---------------------------------------------------------------------------
// Table definitions
// ---------------------------------------------------------------------------

/// Simple key-value config (binaries, paths, locale, timeouts, events, parsing).
pub(crate) const SIMPLE: TableDefinition<&str, &str> = TableDefinition::new("config_simple");

/// Official plugin names list.
pub(crate) const PLUGINS: TableDefinition<&str, &[u8]> = TableDefinition::new("config_plugins");

/// Environment variable metadata entries.
pub(crate) const ENV_VARS: TableDefinition<&str, &[u8]> = TableDefinition::new("config_env_vars");

/// Notification records — maps u64 ID → JSON payload.
pub(crate) const NOTIFICATIONS: TableDefinition<u64, &[u8]> = TableDefinition::new("notifications");

/// Notification auto-increment counter (single key "next_id" → u64).
pub(crate) const NOTIF_COUNTER: TableDefinition<&str, u64> = TableDefinition::new("notif_counter");
