//! Target management commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::target`.

use tauri::{AppHandle, State};

use crate::application::services::target as target_svc;
use crate::domain::error::AppResult;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::TargetInfo;
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::parse_target_list;

/// List targets for a toolchain.
#[tauri::command]
pub async fn list_targets(
    app: AppHandle,
    rustup_path: String,
    toolchain: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<TargetInfo>> {
    let parsing = state.config_cache.get_parsing(&*state.store);
    target_svc::list_targets(
        &app,
        &*state.query_cache,
        &parsing,
        &rustup_path,
        &toolchain,
    )
    .await
}

/// Add a target to a toolchain.
#[tauri::command]
pub async fn add_target(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    toolchain: String,
    target: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    target_svc::add_target(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        &rustup_path,
        &toolchain,
        &target,
    )
    .await
}

/// Remove a target from a toolchain.
#[tauri::command]
pub async fn remove_target(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    toolchain: String,
    target: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    target_svc::remove_target(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        &rustup_path,
        &toolchain,
        &target,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_target_list() {
        let output =
            "x86_64-pc-windows-msvc (installed)\nx86_64-pc-windows-gnu\naarch64-unknown-linux-gnu";
        let result = parse_target_list(output, "(installed)", "(default)");
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].name, "x86_64-pc-windows-msvc");
        assert!(result[0].installed);
        assert!(!result[1].installed);
    }

    #[test]
    fn test_parse_target_list_empty() {
        let result = parse_target_list("", "(installed)", "(default)");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_target_list_with_default() {
        let output = "x86_64-pc-windows-msvc (installed) (default)\naarch64-pc-windows-msvc";
        let result = parse_target_list(output, "(installed)", "(default)");
        assert_eq!(result.len(), 2);
        assert!(result[0].installed);
        assert_eq!(result[0].name, "x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_parse_target_list_many() {
        let output = "x86_64-pc-windows-msvc (installed)\nx86_64-pc-windows-gnu (installed)\naarch64-unknown-linux-gnu\nwasm32-unknown-unknown";
        let result = parse_target_list(output, "(installed)", "(default)");
        assert_eq!(result.len(), 4);
        assert!(result[0].installed);
        assert!(result[1].installed);
        assert!(!result[2].installed);
        assert!(!result[3].installed);
    }
}
