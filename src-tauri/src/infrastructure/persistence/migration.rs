//! Migration of legacy config.toml values into the redb database.

use std::collections::HashMap;
use std::path::Path;

use redb::Database;

use super::tables::{ENV_VARS, PLUGINS, SIMPLE};
use crate::domain::config_keys::keys;
use crate::domain::toolchain::entity::EnvVarEntryConfig;

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// TOML migration
// ---------------------------------------------------------------------------

/// Migrate data from a config.toml file into the redb database.
///
/// Only non-default values are written; keys that match defaults are skipped
/// to keep the database compact and allow future default-value changes to
/// take effect automatically.
pub fn migrate_from_toml(db: &Database, toml_path: &Path) -> Result<bool, String> {
    let content = std::fs::read_to_string(toml_path)
        .map_err(|e| format!("failed to read config.toml: {e}"))?;
    let app_config: crate::infrastructure::config::AppConfig =
        toml::from_str(&content).map_err(|e| format!("failed to parse config.toml: {e}"))?;

    let defaults = crate::infrastructure::config::AppConfig::default();
    let is_default = app_config == defaults;

    let write_tx = db.begin_write().map_err(|e| format!("db write tx: {e}"))?;

    // Always write app metadata from config.toml to ensure database stays in sync
    {
        let mut table = write_tx
            .open_table(SIMPLE)
            .map_err(|e| format!("open SIMPLE: {e}"))?;

        let current_version = crate::infrastructure::config::defaults::app_version();
        table
            .insert(keys::APP_NAME, app_config.app.name.as_str())
            .map_err(|e| format!("insert app.name: {e}"))?;
        table
            .insert(keys::APP_VERSION, current_version.as_str())
            .map_err(|e| format!("insert app.version: {e}"))?;
        table
            .insert(keys::APP_DESCRIPTION, app_config.app.description.as_str())
            .map_err(|e| format!("insert app.description: {e}"))?;
    }

    if is_default {
        write_tx.commit().map_err(|e| format!("commit: {e}"))?;
        return Ok(false); // nothing else to migrate
    }

    // Simple string fields
    {
        let mut table = write_tx
            .open_table(SIMPLE)
            .map_err(|e| format!("open SIMPLE: {e}"))?;

        macro_rules! maybe_write {
            ($key:expr, $val:expr, $default:expr) => {
                if $val != $default {
                    table
                        .insert($key, $val.as_str())
                        .map_err(|e| format!("insert {key}: {e}", key = $key))?;
                }
            };
        }

        maybe_write!(
            keys::BIN_RUSTUP,
            app_config.binaries.rustup,
            defaults.binaries.rustup
        );
        maybe_write!(
            keys::BIN_CARGO,
            app_config.binaries.cargo,
            defaults.binaries.cargo
        );
        maybe_write!(
            keys::PATHS_CARGO_BIN_RELATIVE,
            app_config.paths.cargo_bin_relative,
            defaults.paths.cargo_bin_relative
        );
        maybe_write!(
            keys::LOCALE_FORCE,
            app_config.locale.force_locale,
            defaults.locale.force_locale
        );
        // Locale codes and metadata (stored as JSON)
        if app_config.locale.codes != defaults.locale.codes {
            let codes_json = serde_json::to_string(&app_config.locale.codes)
                .unwrap_or_else(|_| "[]".to_string());
            table
                .insert(keys::LOCALE_CODES, codes_json.as_str())
                .map_err(|e| format!("insert locale.codes: {e}"))?;
        }
        if app_config.locale.meta != defaults.locale.meta {
            let meta_json =
                serde_json::to_string(&app_config.locale.meta).unwrap_or_else(|_| "{}".to_string());
            table
                .insert(keys::LOCALE_META, meta_json.as_str())
                .map_err(|e| format!("insert locale.meta: {e}"))?;
        }
        if app_config.timeouts.cargo_search_seconds != defaults.timeouts.cargo_search_seconds {
            table
                .insert(
                    keys::TIMEOUT_CARGO_SEARCH,
                    app_config
                        .timeouts
                        .cargo_search_seconds
                        .to_string()
                        .as_str(),
                )
                .map_err(|e| format!("insert timeouts.cargo_search_seconds: {e}"))?;
        }
        maybe_write!(
            keys::EVENT_INSTALL_LOG,
            app_config.events.install_log,
            defaults.events.install_log
        );
        maybe_write!(
            keys::EVENT_INSTALL_FINISHED,
            app_config.events.install_finished,
            defaults.events.install_finished
        );
        maybe_write!(
            keys::EVENT_PLUGIN_INSTALL_LOG,
            app_config.events.plugin_install_log,
            defaults.events.plugin_install_log
        );
        maybe_write!(
            keys::EVENT_PLUGIN_INSTALL_FINISHED,
            app_config.events.plugin_install_finished,
            defaults.events.plugin_install_finished
        );
        maybe_write!(
            keys::EVENT_UPDATE_LOG,
            app_config.events.update_log,
            defaults.events.update_log
        );
        maybe_write!(
            keys::EVENT_UPDATE_FINISHED,
            app_config.events.update_finished,
            defaults.events.update_finished
        );
        maybe_write!(
            keys::PARSING_DEFAULT_MARKER,
            app_config.parsing.default_marker,
            defaults.parsing.default_marker
        );
        maybe_write!(
            keys::PARSING_ACTIVE_MARKER,
            app_config.parsing.active_marker,
            defaults.parsing.active_marker
        );
        maybe_write!(
            keys::PARSING_INSTALLED_MARKER,
            app_config.parsing.installed_marker,
            defaults.parsing.installed_marker
        );
        maybe_write!(
            keys::PARSING_NO_OVERRIDES,
            app_config.parsing.no_overrides,
            defaults.parsing.no_overrides
        );
        maybe_write!(
            keys::PARSING_UP_TO_DATE,
            app_config.parsing.up_to_date,
            defaults.parsing.up_to_date
        );
        maybe_write!(
            keys::PARSING_UPDATE_AVAILABLE,
            app_config.parsing.update_available,
            defaults.parsing.update_available
        );
        maybe_write!(
            keys::PARSING_VERSION_SEPARATOR,
            app_config.parsing.version_separator,
            defaults.parsing.version_separator
        );
        maybe_write!(
            keys::PARSING_STATUS_SEPARATOR,
            app_config.parsing.status_separator,
            defaults.parsing.status_separator
        );
        maybe_write!(
            keys::PARSING_CARGO_PREFIX,
            app_config.parsing.cargo_prefix,
            defaults.parsing.cargo_prefix
        );
    }

    // Plugin names
    if app_config.plugins.official.names != defaults.plugins.official.names {
        let mut table = write_tx
            .open_table(PLUGINS)
            .map_err(|e| format!("open PLUGINS: {e}"))?;
        let data = serde_json::to_vec(&app_config.plugins.official.names)
            .map_err(|e| format!("serialize plugins: {e}"))?;
        table
            .insert("official", data.as_slice())
            .map_err(|e| format!("insert plugins: {e}"))?;
    }

    // Env vars
    {
        let mut table = write_tx
            .open_table(ENV_VARS)
            .map_err(|e| format!("open ENV_VARS: {e}"))?;

        let categories: [(&str, &HashMap<String, EnvVarEntryConfig>); 5] = [
            ("paths_cache", &app_config.env_vars.paths_cache),
            ("network_proxy", &app_config.env_vars.network_proxy),
            ("build_perf", &app_config.env_vars.build_perf),
            ("debug_diag", &app_config.env_vars.debug_diag),
            ("misc", &app_config.env_vars.misc),
        ];
        let default_categories: [(&str, &HashMap<String, EnvVarEntryConfig>); 5] = [
            ("paths_cache", &defaults.env_vars.paths_cache),
            ("network_proxy", &defaults.env_vars.network_proxy),
            ("build_perf", &defaults.env_vars.build_perf),
            ("debug_diag", &defaults.env_vars.debug_diag),
            ("misc", &defaults.env_vars.misc),
        ];

        for (i, (category, vars)) in categories.into_iter().enumerate() {
            let (_, default_vars) = default_categories[i];
            for (var_name, entry) in vars {
                // Only write if different from default
                let is_default = default_vars.get(var_name).is_some_and(|d| {
                    d.rec == entry.rec
                        && d.def == entry.def
                        && d.description == entry.description
                        && d.notes == entry.notes
                });
                if !is_default {
                    let key = format!("{category}::{var_name}");
                    let data = serde_json::to_vec(entry)
                        .map_err(|e| format!("serialize env var {key}: {e}"))?;
                    table
                        .insert(key.as_str(), data.as_slice())
                        .map_err(|e| format!("insert env var {key}: {e}"))?;
                }
            }
        }
    }

    write_tx
        .commit()
        .map_err(|e| format!("commit migration: {e}"))?;

    Ok(true)
}
