//! Toolchain update commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::update`.

use tauri::{AppHandle, State};

use crate::application::services::update as update_svc;
use crate::domain::config_keys::keys;
use crate::domain::error::AppResult;
use crate::infrastructure::logger;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::{NetworkDiagResult, UpdateInfo};
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::{is_valid_toolchain_name, parse_check_update};

fn read_retry_config(store: &dyn crate::domain::repository::DataStore) -> (u32, u64) {
    let batch = store.get_config_batch(&[keys::RETRY_UPDATE_MAX, keys::RETRY_UPDATE_DELAY]);
    let max_retries: u32 = batch
        .get(keys::RETRY_UPDATE_MAX)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2);
    let retry_delay_ms: u64 = batch
        .get(keys::RETRY_UPDATE_DELAY)
        .and_then(|s| s.parse().ok())
        .unwrap_or(3000);
    (max_retries, retry_delay_ms)
}

/// Check for available updates with a configurable timeout.
///
/// Results are cached for the duration of the global QueryCache TTL (60s)
/// to avoid repeated network requests when the user navigates back and forth.
/// The cache is invalidated automatically after any toolchain install/uninstall
/// or update operation.
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    rustup_path: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<UpdateInfo>> {
    logger::logger().log_request("check_update", &format!("rustup_path={:?}", rustup_path));
    let timeout_secs = state.config_cache.get_timeout_rustup_check(&*state.store);
    let parsing = state.config_cache.get_parsing(&*state.store);
    update_svc::check_update(
        &app,
        &app,
        &*state.query_cache,
        &parsing,
        timeout_secs,
        &rustup_path,
    )
    .await
}

/// Update all toolchains with streaming output and retry support.
#[tauri::command]
pub async fn update_all(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    let (max_retries, retry_delay_ms) = read_retry_config(&*state.store);
    update_svc::update_all(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        max_retries,
        retry_delay_ms,
        &rustup_path,
    )
    .await
}

/// Update rustup itself with streaming output and retry support.
#[tauri::command]
pub async fn update_rustup(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    let (max_retries, retry_delay_ms) = read_retry_config(&*state.store);
    update_svc::update_rustup(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        max_retries,
        retry_delay_ms,
        &rustup_path,
    )
    .await
}

/// Test network connectivity to the update server for diagnostics.
#[tauri::command]
pub async fn diag_network(app: AppHandle) -> AppResult<NetworkDiagResult> {
    update_svc::diag_network(&app, &app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_check_update_uptodate() {
        let output = "stable-x86_64-pc-windows-msvc - Up to date : 1.75.0 (82e1608df 2023-12-21)";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert_eq!(result.len(), 1);
        assert!(result[0].up_to_date);
        assert_eq!(result[0].toolchain, "stable-x86_64-pc-windows-msvc");
        assert!(result[0].new_version.is_none());
    }

    #[test]
    fn test_parse_check_update_available() {
        let output =
            "nightly-x86_64-pc-windows-msvc - Update available : 1.77.0-nightly -> 1.78.0-nightly";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert_eq!(result.len(), 1);
        assert!(!result[0].up_to_date);
        assert_eq!(result[0].new_version.as_deref(), Some("1.78.0-nightly"));
    }

    #[test]
    fn test_parse_check_update_mixed() {
        let output = "stable-x86_64-pc-windows-msvc - Up to date : 1.75.0\nnightly-x86_64-pc-windows-msvc - Update available : 1.77.0-nightly -> 1.78.0-nightly";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert_eq!(result.len(), 2);
        assert!(result[0].up_to_date);
        assert!(!result[1].up_to_date);
    }

    #[test]
    fn test_parse_check_update_empty() {
        let result = parse_check_update("", " - ", "Up to date", "Update available", " -> ");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_check_update_unknown_status() {
        let output = "stable-x86_64-pc-windows-msvc - Some unknown status";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_check_update_invalid_toolchain_name() {
        let output = "info: syncing channel updates - some status text";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_check_update_no_arrow() {
        let output = "nightly-x86_64-pc-windows-msvc - Update available : 1.80.0-nightly";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert_eq!(result.len(), 1);
        assert!(!result[0].up_to_date);
        assert_eq!(result[0].current_version.as_deref(), Some("1.80.0-nightly"));
        assert!(result[0].new_version.is_none());
    }

    #[test]
    fn test_parse_check_update_uptodate_no_version() {
        let output = "stable-x86_64-pc-windows-msvc - Up to date";
        let result = parse_check_update(output, " - ", "Up to date", "Update available", " -> ");
        assert_eq!(result.len(), 1);
        assert!(result[0].up_to_date);
        assert!(result[0].current_version.is_none());
    }
}
