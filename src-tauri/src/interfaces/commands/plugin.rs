//! Cargo plugin management commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::plugin`.

use tauri::{AppHandle, State};

use crate::application::services::plugin as plugin_svc;
use crate::domain::config_keys::keys;
use crate::domain::error::AppResult;
use crate::infrastructure::logger;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::{CargoPluginInfo, SearchResult};
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::{parse_cargo_plugin_list, parse_search_results};

/// List installed cargo plugins.
#[tauri::command]
pub async fn list_cargo_plugins(
    app: AppHandle,
    cargo_path: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<CargoPluginInfo>> {
    logger::logger().info("plugin", "list_cargo_plugins requested");
    let parsing = state.config_cache.get_parsing(&*state.store);
    let official_names = (*state.store).get_plugin_names();
    plugin_svc::list_cargo_plugins(&app, &parsing, &cargo_path, &official_names).await
}

/// Install a cargo plugin with streaming output.
#[tauri::command]
pub async fn install_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    cargo_path: String,
    crate_name: String,
) -> AppResult<()> {
    logger::logger().log_request(
        "install_plugin",
        &format!("cargo_path={:?}, crate_name={:?}", cargo_path, crate_name),
    );
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    plugin_svc::install_plugin(
        &app,
        &app,
        &state.task_state,
        &events,
        &locale_key,
        &cargo_path,
        &crate_name,
    )
    .await
}

/// Update a cargo plugin to the latest version.
#[tauri::command]
pub async fn update_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    cargo_path: String,
    crate_name: String,
) -> AppResult<()> {
    logger::logger().log_request(
        "update_plugin",
        &format!("cargo_path={:?}, crate_name={:?}", cargo_path, crate_name),
    );
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    plugin_svc::update_plugin(
        &app,
        &app,
        &state.task_state,
        &events,
        &locale_key,
        &cargo_path,
        &crate_name,
    )
    .await
}

/// Check for updates for installed plugins.
#[tauri::command]
pub async fn check_plugin_updates(
    app: AppHandle,
    cargo_path: String,
    plugins: Vec<(String, String)>,
    state: State<'_, AppState>,
) -> AppResult<Vec<(String, bool)>> {
    logger::logger().log_request(
        "check_plugin_updates",
        &format!("cargo_path={:?}, plugins={:?}", cargo_path, plugins),
    );
    let timeout = (*state.store)
        .get_config(keys::TIMEOUT_CARGO_SEARCH)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(crate::infrastructure::config::defaults::cargo_search_seconds);
    plugin_svc::check_plugin_updates(&app, &cargo_path, plugins, timeout).await
}

/// Uninstall a cargo plugin.
#[tauri::command]
pub async fn uninstall_plugin(
    app: AppHandle,
    cargo_path: String,
    crate_name: String,
) -> AppResult<()> {
    logger::logger().info(
        "plugin",
        &format!("uninstall_plugin requested: {}", crate_name),
    );
    plugin_svc::uninstall_plugin(&app, &app, &cargo_path, &crate_name).await
}

/// Search for cargo plugins using `cargo search`.
#[tauri::command]
pub async fn search_plugins(
    app: AppHandle,
    cargo_path: String,
    query: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<SearchResult>> {
    logger::logger().log_request(
        "search_plugins",
        &format!("cargo_path={:?}, query={:?}", cargo_path, query),
    );
    let timeout = (*state.store)
        .get_config(keys::TIMEOUT_CARGO_SEARCH)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(crate::infrastructure::config::defaults::cargo_search_seconds);
    plugin_svc::search_plugins(&app, &cargo_path, &query, timeout).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_config_values() -> (String, Vec<String>) {
        (
            "cargo-".to_string(),
            vec![
                "cargo-clippy".to_string(),
                "cargo-fmt".to_string(),
                "cargo-miri".to_string(),
                "cargo-rustdoc".to_string(),
                "cargo-test-fixture".to_string(),
                "rustfmt".to_string(),
                "clippy".to_string(),
                "miri".to_string(),
            ],
        )
    }

    #[test]
    fn test_parse_cargo_plugin_list() {
        let (prefix, official) = default_config_values();
        let output = "cargo-audit v0.18.3:\n    cargo-audit\ncargo-expand v1.0.0:\n    cargo-expand\nrust-script v0.3.0:\n    rust-script";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].name, "audit");
        assert_eq!(result[0].crate_name, "cargo-audit");
        assert_eq!(result[0].version, "0.18.3");
        assert!(!result[0].is_official);
        assert_eq!(result[1].name, "expand");
        assert_eq!(result[2].name, "rust-script");
        assert_eq!(result[2].crate_name, "rust-script");
    }

    #[test]
    fn test_parse_cargo_plugin_list_non_cargo_prefix() {
        let (prefix, official) = default_config_values();
        let output = "crm v0.2.3:\n    crm.exe";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "crm");
        assert_eq!(result[0].crate_name, "crm");
        assert_eq!(result[0].version, "0.2.3");
    }

    #[test]
    fn test_parse_cargo_plugin_list_empty() {
        let (prefix, official) = default_config_values();
        let result = parse_cargo_plugin_list("", &prefix, &official);
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_cargo_plugin_list_no_cargo_prefix() {
        let (prefix, official) = default_config_values();
        let output = "some-tool v1.0.0:\n    some-tool";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "some-tool");
        assert_eq!(result[0].crate_name, "some-tool");
    }

    #[test]
    fn test_parse_cargo_plugin_list_multiple() {
        let (prefix, official) = default_config_values();
        let output = "cargo-audit v0.18.3:\n    cargo-audit\ncargo-clippy v0.1.0:\n    cargo-clippy\ncargo-outdated v0.12.0:\n    cargo-outdated";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].name, "audit");
        assert!(!result[0].is_official);
        assert_eq!(result[1].name, "clippy");
        assert!(result[1].is_official);
        assert_eq!(result[2].name, "outdated");
        assert_eq!(result[2].version, "0.12.0");
    }

    #[test]
    fn test_parse_cargo_plugin_list_no_colon() {
        let (prefix, official) = default_config_values();
        let output = "cargo-audit v0.18.3\n    cargo-audit";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_cargo_plugin_list_no_version() {
        let (prefix, official) = default_config_values();
        let output = "cargo-audit:\n    cargo-audit";
        let result = parse_cargo_plugin_list(output, &prefix, &official);
        assert!(result.is_empty());
    }
}
