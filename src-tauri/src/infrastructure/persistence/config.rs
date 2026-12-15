//! Settings JSON storage and batch config readers.

use redb::Database;

use super::simple::{get_simple, set_simple};
use crate::domain::config_keys::keys;
use crate::domain::repository::ConfigRepository;
use crate::domain::toolchain::entity::{EventsConfigValues, ParsingConfigValues};
use crate::infrastructure::config::defaults;

// ---------------------------------------------------------------------------
// Settings (application-level user preferences)
// ---------------------------------------------------------------------------

const SETTINGS_KEY: &str = "settings";

/// Read user settings as a JSON string from the `config_simple` table.
pub fn get_settings_json(db: &Database) -> Option<String> {
    get_simple(db, SETTINGS_KEY)
}

/// Write user settings as a JSON string to the `config_simple` table.
pub fn set_settings_json(db: &Database, json: &str) -> Result<(), redb::Error> {
    set_simple(db, SETTINGS_KEY, json)
}

// ---------------------------------------------------------------------------
// Batch config readers (one transaction per config section)
// ---------------------------------------------------------------------------

/// Read all app metadata values.
pub fn get_app_metadata(repo: &dyn ConfigRepository) -> (String, String, String) {
    // If config.toml exists, always prefer its values over database
    if has_config_file() {
        return get_app_metadata_from_config();
    }

    // Otherwise fall back to database values
    let batch = repo.get_config_batch(&[keys::APP_NAME, keys::APP_VERSION, keys::APP_DESCRIPTION]);
    (
        batch
            .get(keys::APP_NAME)
            .cloned()
            .unwrap_or_else(defaults::app_name),
        batch
            .get(keys::APP_VERSION)
            .cloned()
            .unwrap_or_else(defaults::app_version),
        batch
            .get(keys::APP_DESCRIPTION)
            .cloned()
            .unwrap_or_else(defaults::app_description),
    )
}

pub fn ensure_version_in_db(db: &Database) {
    let current_version = env!("CARGO_PKG_VERSION");
    let stored = get_simple(db, keys::APP_VERSION);
    if stored.as_deref() != Some(current_version) {
        let _ = set_simple(db, keys::APP_VERSION, current_version);
        crate::infrastructure::logger::logger().info(
            crate::domain::toolchain::constants::log_module::STARTUP,
            &format!(
                "Updated stored app version: {:?} -> {}",
                stored, current_version
            ),
        );
    }
}

/// Check if config.toml or config.toml.migrated exists and is readable.
fn has_config_file() -> bool {
    let exe_dir = crate::infrastructure::app_paths::app_paths()
        .exe_dir()
        .clone();

    let toml_paths = [
        exe_dir.join("config.toml"),
        exe_dir.join("config.toml.migrated"),
    ];

    for toml_path in &toml_paths {
        if toml_path.exists()
            && let Ok(content) = std::fs::read_to_string(toml_path)
            && toml::from_str::<crate::infrastructure::config::AppConfig>(&content).is_ok()
        {
            return true;
        }
    }
    false
}

/// Try to read app metadata from config.toml or config.toml.migrated.
fn get_app_metadata_from_config() -> (String, String, String) {
    let exe_dir = crate::infrastructure::app_paths::app_paths().exe_dir();

    let toml_paths = [
        exe_dir.join("config.toml"),
        exe_dir.join("config.toml.migrated"),
    ];

    for toml_path in &toml_paths {
        if toml_path.exists()
            && let Ok(content) = std::fs::read_to_string(toml_path)
            && let Ok(config) = toml::from_str::<crate::infrastructure::config::AppConfig>(&content)
        {
            return (config.app.name, config.app.version, config.app.description);
        }
    }

    (
        defaults::app_name(),
        defaults::app_version(),
        defaults::app_description(),
    )
}

/// Read all binaries config values.
pub fn get_binaries_config(repo: &dyn ConfigRepository) -> (String, String) {
    let batch = repo.get_config_batch(&[keys::BIN_RUSTUP, keys::BIN_CARGO]);
    let rustup = batch
        .get(keys::BIN_RUSTUP)
        .cloned()
        .unwrap_or_else(defaults::rustup);
    let cargo = batch
        .get(keys::BIN_CARGO)
        .cloned()
        .unwrap_or_else(defaults::cargo);
    (rustup, cargo)
}

/// Read all events config values.
pub fn get_events_config(repo: &dyn ConfigRepository) -> EventsConfigValues {
    let batch = repo.get_config_batch(&[
        keys::EVENT_INSTALL_LOG,
        keys::EVENT_INSTALL_FINISHED,
        keys::EVENT_PLUGIN_INSTALL_LOG,
        keys::EVENT_PLUGIN_INSTALL_FINISHED,
        keys::EVENT_UPDATE_LOG,
        keys::EVENT_UPDATE_FINISHED,
    ]);
    EventsConfigValues {
        install_log: batch
            .get(keys::EVENT_INSTALL_LOG)
            .cloned()
            .unwrap_or_else(defaults::install_log),
        install_finished: batch
            .get(keys::EVENT_INSTALL_FINISHED)
            .cloned()
            .unwrap_or_else(defaults::install_finished),
        plugin_install_log: batch
            .get(keys::EVENT_PLUGIN_INSTALL_LOG)
            .cloned()
            .unwrap_or_else(defaults::plugin_install_log),
        plugin_install_finished: batch
            .get(keys::EVENT_PLUGIN_INSTALL_FINISHED)
            .cloned()
            .unwrap_or_else(defaults::plugin_install_finished),
        update_log: batch
            .get(keys::EVENT_UPDATE_LOG)
            .cloned()
            .unwrap_or_else(defaults::update_log),
        update_finished: batch
            .get(keys::EVENT_UPDATE_FINISHED)
            .cloned()
            .unwrap_or_else(defaults::update_finished),
    }
}

/// Read all parsing config values.
pub fn get_parsing_config(repo: &dyn ConfigRepository) -> ParsingConfigValues {
    let batch = repo.get_config_batch(&[
        keys::PARSING_DEFAULT_MARKER,
        keys::PARSING_ACTIVE_MARKER,
        keys::PARSING_INSTALLED_MARKER,
        keys::PARSING_NO_OVERRIDES,
        keys::PARSING_UP_TO_DATE,
        keys::PARSING_UPDATE_AVAILABLE,
        keys::PARSING_VERSION_SEPARATOR,
        keys::PARSING_STATUS_SEPARATOR,
        keys::PARSING_CARGO_PREFIX,
    ]);
    ParsingConfigValues {
        default_marker: batch
            .get(keys::PARSING_DEFAULT_MARKER)
            .cloned()
            .unwrap_or_else(defaults::default_marker),
        active_marker: batch
            .get(keys::PARSING_ACTIVE_MARKER)
            .cloned()
            .unwrap_or_else(defaults::active_marker),
        installed_marker: batch
            .get(keys::PARSING_INSTALLED_MARKER)
            .cloned()
            .unwrap_or_else(defaults::installed_marker),
        no_overrides: batch
            .get(keys::PARSING_NO_OVERRIDES)
            .cloned()
            .unwrap_or_else(defaults::no_overrides),
        up_to_date: batch
            .get(keys::PARSING_UP_TO_DATE)
            .cloned()
            .unwrap_or_else(defaults::up_to_date),
        update_available: batch
            .get(keys::PARSING_UPDATE_AVAILABLE)
            .cloned()
            .unwrap_or_else(defaults::update_available),
        version_separator: batch
            .get(keys::PARSING_VERSION_SEPARATOR)
            .cloned()
            .unwrap_or_else(defaults::version_separator),
        status_separator: batch
            .get(keys::PARSING_STATUS_SEPARATOR)
            .cloned()
            .unwrap_or_else(defaults::status_separator),
        cargo_prefix: batch
            .get(keys::PARSING_CARGO_PREFIX)
            .cloned()
            .unwrap_or_else(defaults::cargo_prefix),
    }
}
