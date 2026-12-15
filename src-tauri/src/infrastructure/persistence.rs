//! Persistence layer — redb-backed storage split into focused submodules.
//!
//! Database lifecycle (`open_or_create`) and default seeding live here;
//! CRUD, config readers, migration, the `RedbDataStore` repository impls and
//! notification storage are re-exported from the submodules below so that
//! `crate::infrastructure::db::*` paths keep working unchanged.

use std::collections::HashMap;
use std::path::Path;

use redb::{Database, ReadableTableMetadata, WriteTransaction};

use crate::domain::config_keys::keys;
use crate::domain::toolchain::entity::EnvVarEntryConfig;
use crate::infrastructure::config::defaults;

#[cfg(test)]
use std::sync::Arc;

mod config;
mod env_vars;
mod histver;
mod migration;
mod notifications;
mod simple;
mod store;
mod tables;

use tables::{ENV_VARS, PLUGINS, SIMPLE};

pub use config::*;
pub use env_vars::*;
pub use migration::*;
pub use notifications::*;
pub use simple::*;
pub use store::*;

// ---------------------------------------------------------------------------
// Database lifecycle
// ---------------------------------------------------------------------------

/// Open an existing database or create a new one at `path`, seeding defaults.
pub fn open_or_create(path: &Path) -> Result<Database, redb::Error> {
    let db = Database::create(path)?;
    seed_defaults_if_empty(&db)?;
    Ok(db)
}

/// Write all default values when the database is freshly created (no keys yet).
fn seed_defaults_if_empty(db: &Database) -> Result<(), redb::Error> {
    let write_tx = db.begin_write()?;
    {
        let table = write_tx.open_table(SIMPLE)?;
        if table.len()? > 0 {
            return Ok(());
        }
    }
    seed_simple_defaults(&write_tx)?;
    seed_plugin_defaults(&write_tx)?;
    seed_env_var_defaults(&write_tx)?;
    write_tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Internal: seed default data into a fresh database
// ---------------------------------------------------------------------------

fn seed_simple_defaults(write_tx: &WriteTransaction) -> Result<(), redb::Error> {
    let mut table = write_tx.open_table(SIMPLE)?;
    table.insert(keys::APP_NAME, defaults::app_name().as_str())?;
    table.insert(keys::APP_VERSION, defaults::app_version().as_str())?;
    table.insert(keys::APP_DESCRIPTION, defaults::app_description().as_str())?;
    table.insert(keys::BIN_RUSTUP, defaults::rustup().as_str())?;
    table.insert(keys::BIN_CARGO, defaults::cargo().as_str())?;
    table.insert(
        keys::PATHS_CARGO_BIN_RELATIVE,
        defaults::cargo_bin_relative().as_str(),
    )?;
    table.insert(keys::LOCALE_FORCE, defaults::force_locale().as_str())?;
    table.insert(
        keys::TIMEOUT_CARGO_SEARCH,
        defaults::cargo_search_seconds().to_string().as_str(),
    )?;
    table.insert(
        keys::TIMEOUT_RUSTUP_CHECK,
        defaults::rustup_check_seconds().to_string().as_str(),
    )?;
    table.insert(keys::EVENT_INSTALL_LOG, defaults::install_log().as_str())?;
    table.insert(
        keys::EVENT_INSTALL_FINISHED,
        defaults::install_finished().as_str(),
    )?;
    table.insert(
        keys::EVENT_PLUGIN_INSTALL_LOG,
        defaults::plugin_install_log().as_str(),
    )?;
    table.insert(
        keys::EVENT_PLUGIN_INSTALL_FINISHED,
        defaults::plugin_install_finished().as_str(),
    )?;
    table.insert(keys::EVENT_UPDATE_LOG, defaults::update_log().as_str())?;
    table.insert(
        keys::EVENT_UPDATE_FINISHED,
        defaults::update_finished().as_str(),
    )?;
    table.insert(
        keys::PARSING_DEFAULT_MARKER,
        defaults::default_marker().as_str(),
    )?;
    table.insert(
        keys::PARSING_ACTIVE_MARKER,
        defaults::active_marker().as_str(),
    )?;
    table.insert(
        keys::PARSING_INSTALLED_MARKER,
        defaults::installed_marker().as_str(),
    )?;
    table.insert(
        keys::PARSING_NO_OVERRIDES,
        defaults::no_overrides().as_str(),
    )?;
    table.insert(keys::PARSING_UP_TO_DATE, defaults::up_to_date().as_str())?;
    table.insert(
        keys::PARSING_UPDATE_AVAILABLE,
        defaults::update_available().as_str(),
    )?;
    table.insert(
        keys::PARSING_VERSION_SEPARATOR,
        defaults::version_separator().as_str(),
    )?;
    table.insert(
        keys::PARSING_STATUS_SEPARATOR,
        defaults::status_separator().as_str(),
    )?;
    table.insert(
        keys::PARSING_CARGO_PREFIX,
        defaults::cargo_prefix().as_str(),
    )?;
    Ok(())
}

fn seed_plugin_defaults(write_tx: &WriteTransaction) -> Result<(), redb::Error> {
    let mut table = write_tx.open_table(PLUGINS)?;
    let names = defaults::plugin_names();
    // B1例外: 固定结构体序列化理论不可失败；错误类型 redb::Error 无法表达序列化错误
    let data = serde_json::to_vec(&names).expect("serializing plugin names should not fail");
    table.insert("official", data.as_slice())?;
    Ok(())
}

fn seed_env_var_defaults(write_tx: &WriteTransaction) -> Result<(), redb::Error> {
    let table = write_tx.open_table(ENV_VARS)?;
    // Guard: if env vars are already initialized, skip re-seeding to
    // preserve any user customizations (e.g. descriptions, notes).
    if table.len()? > 0 {
        return Ok(());
    }
    drop(table);
    let mut table = write_tx.open_table(ENV_VARS)?;
    let defaults = crate::infrastructure::config::EnvVarsConfig::default();

    let categories: [(&str, &HashMap<String, EnvVarEntryConfig>); 5] = [
        ("paths_cache", &defaults.paths_cache),
        ("network_proxy", &defaults.network_proxy),
        ("build_perf", &defaults.build_perf),
        ("debug_diag", &defaults.debug_diag),
        ("misc", &defaults.misc),
    ];

    for (category, vars) in categories {
        for (var_name, entry) in vars {
            let key = format!("{category}::{var_name}");
            // B1例外: 固定结构体序列化理论不可失败；错误类型 redb::Error 无法表达序列化错误
            let data = serde_json::to_vec(entry).expect("serializing env var should not fail");
            table.insert(key.as_str(), data.as_slice())?;
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::toolchain::entity::EnvVarEntryConfig;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_db() -> Database {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("rustverse_test_db_{id}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.redb");
        Database::create(&path).unwrap()
    }

    #[test]
    fn test_open_or_create_seeds_defaults() {
        let dir = std::env::temp_dir().join("rustverse_test_open_create");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.redb");

        let db = open_or_create(&path).unwrap();

        // Verify simple values are seeded
        assert_eq!(
            get_simple(&db, keys::BIN_RUSTUP),
            Some("rustup".to_string())
        );
        assert_eq!(get_simple(&db, keys::BIN_CARGO), Some("cargo".to_string()));
        assert_eq!(get_simple(&db, keys::LOCALE_FORCE), Some("C".to_string()));
        assert_eq!(
            get_simple(&db, keys::TIMEOUT_CARGO_SEARCH),
            Some("30".to_string())
        );

        // Verify plugin names
        let names = get_plugin_names(&db);
        assert!(names.contains(&"cargo-clippy".to_string()));
        assert!(names.contains(&"miri".to_string()));

        // Verify env vars
        let env_vars = get_env_vars(&db);
        assert!(env_vars.contains_key("paths_cache"));
        assert!(env_vars["paths_cache"].contains_key("RUSTUP_HOME"));
    }

    #[test]
    fn test_simple_crud() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        // Read default
        assert_eq!(get_simple(&db, keys::LOCALE_FORCE), Some("C".to_string()));

        // Update
        set_simple(&db, keys::LOCALE_FORCE, "zh_CN").unwrap();
        assert_eq!(
            get_simple(&db, keys::LOCALE_FORCE),
            Some("zh_CN".to_string())
        );

        // Delete
        let removed = delete_simple(&db, keys::LOCALE_FORCE).unwrap();
        assert!(removed);
        assert_eq!(get_simple(&db, keys::LOCALE_FORCE), None);

        // Delete non-existent
        let removed = delete_simple(&db, "nonexistent").unwrap();
        assert!(!removed);
    }

    #[test]
    fn test_simple_batch_read() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        let batch = get_simple_batch(&db, &[keys::BIN_RUSTUP, keys::BIN_CARGO, "nonexistent"]);
        assert_eq!(batch[keys::BIN_RUSTUP], "rustup");
        assert_eq!(batch[keys::BIN_CARGO], "cargo");
        assert!(!batch.contains_key("nonexistent"));
    }

    #[test]
    fn test_plugin_names_crud() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        let mut names = get_plugin_names(&db);
        names.push("cargo-custom".to_string());
        set_plugin_names(&db, &names).unwrap();

        let loaded = get_plugin_names(&db);
        assert!(loaded.contains(&"cargo-custom".to_string()));
        assert_eq!(loaded.len(), names.len());
    }

    #[test]
    fn test_env_vars_crud() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        // Read default
        let rustup_vars = get_env_vars_by_category(&db, "paths_cache");
        assert!(rustup_vars.contains_key("RUSTUP_HOME"));

        // Add new entry
        let entry = EnvVarEntryConfig {
            rec: Some("/custom".to_string()),
            def: None,
            description: "Custom var".to_string(),
            notes: "Test note".to_string(),
        };
        set_env_var_entry(&db, "paths_cache", "CUSTOM_VAR", &entry).unwrap();

        let rustup_vars = get_env_vars_by_category(&db, "paths_cache");
        assert!(rustup_vars.contains_key("CUSTOM_VAR"));
        assert_eq!(rustup_vars["CUSTOM_VAR"].description, "Custom var");

        // Delete entry
        let removed = delete_env_var_entry(&db, "paths_cache", "CUSTOM_VAR").unwrap();
        assert!(removed);

        let rustup_vars = get_env_vars_by_category(&db, "paths_cache");
        assert!(!rustup_vars.contains_key("CUSTOM_VAR"));
    }

    #[test]
    fn test_binaries_config() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();
        let store = RedbDataStore::new(Arc::new(db));

        let (rustup, cargo) = get_binaries_config(&store);
        assert_eq!(rustup, "rustup");
        assert_eq!(cargo, "cargo");
    }

    #[test]
    fn test_events_config() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();
        let store = RedbDataStore::new(Arc::new(db));

        let events = get_events_config(&store);
        assert_eq!(events.install_log, "install-log");
        assert_eq!(events.update_finished, "update-finished");
    }

    #[test]
    fn test_parsing_config() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();
        let store = RedbDataStore::new(Arc::new(db));

        let parsing = get_parsing_config(&store);
        assert_eq!(parsing.default_marker, "(default)");
        assert_eq!(parsing.cargo_prefix, "cargo-");
    }

    #[test]
    fn test_get_simple_missing_key_returns_none() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        assert_eq!(get_simple(&db, "nonexistent.key"), None);
    }

    #[test]
    fn test_env_vars_by_category_nonexistent() {
        let db = test_db();
        seed_defaults_if_empty(&db).unwrap();

        let result = get_env_vars_by_category(&db, "nonexistent");
        assert!(result.is_empty());
    }

    #[test]
    fn test_reopen_database_preserves_data() {
        let dir = std::env::temp_dir().join("rustverse_test_reopen");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.redb");

        {
            let db = open_or_create(&path).unwrap();
            set_simple(&db, keys::LOCALE_FORCE, "zh_CN").unwrap();
        }

        // Reopen
        let db = Database::create(&path).unwrap();
        assert_eq!(
            get_simple(&db, keys::LOCALE_FORCE),
            Some("zh_CN".to_string())
        );
    }
}
