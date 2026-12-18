//! Settings JSON storage and batch config readers.

use std::path::Path;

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
///
/// 版本号始终取当前运行二进制的编译期版本：更新安装目录里遗留的
/// `config.toml` / `config.toml.migrated` 以及旧数据库记录都可能在原地升级后
/// 仍保留旧版本号，不能作为版本来源。
pub fn get_app_metadata(repo: &dyn ConfigRepository) -> (String, String, String) {
    get_app_metadata_for_dir(
        repo,
        crate::infrastructure::app_paths::app_paths().exe_dir(),
    )
}

/// `get_app_metadata` 的可测试版本：显式传入安装目录以读取 name/description。
pub fn get_app_metadata_for_dir(
    repo: &dyn ConfigRepository,
    exe_dir: &Path,
) -> (String, String, String) {
    let version = defaults::app_version();

    if let Some((name, description)) = read_app_name_description(exe_dir) {
        return (name, version, description);
    }

    let batch = repo.get_config_batch(&[keys::APP_NAME, keys::APP_DESCRIPTION]);
    (
        batch
            .get(keys::APP_NAME)
            .cloned()
            .unwrap_or_else(defaults::app_name),
        version,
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

/// Try to read app name/description from config.toml or config.toml.migrated.
///
/// 仅用于读取展示名称与描述，版本号不从此处读取。
fn read_app_name_description(exe_dir: &Path) -> Option<(String, String)> {
    let toml_paths = [
        exe_dir.join("config.toml"),
        exe_dir.join("config.toml.migrated"),
    ];

    for toml_path in &toml_paths {
        if toml_path.exists()
            && let Ok(content) = std::fs::read_to_string(toml_path)
            && let Ok(config) = toml::from_str::<crate::infrastructure::config::AppConfig>(&content)
        {
            return Some((config.app.name, config.app.description));
        }
    }

    None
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
