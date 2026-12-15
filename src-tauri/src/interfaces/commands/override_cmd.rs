//! Toolchain override commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::overrides`.

use tauri::{AppHandle, State};

use crate::application::services::overrides as overrides_svc;
use crate::domain::error::AppResult;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::OverrideInfo;
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::parse_override_list;

/// Get the override for a specific directory.
#[tauri::command]
pub async fn get_override(
    app: AppHandle,
    rustup_path: String,
    dir_path: String,
    state: State<'_, AppState>,
) -> AppResult<Option<OverrideInfo>> {
    let parsing = state.config_cache.get_parsing(&*state.store);
    overrides_svc::get_override(&app, &parsing, &rustup_path, &dir_path).await
}

/// Set a toolchain override for a directory.
#[tauri::command]
pub async fn set_override(
    app: AppHandle,
    rustup_path: String,
    dir_path: String,
    toolchain: String,
) -> AppResult<()> {
    overrides_svc::set_override(&app, &app, &rustup_path, &dir_path, &toolchain).await
}

/// Remove a toolchain override for a directory.
#[tauri::command]
pub async fn remove_override(
    app: AppHandle,
    rustup_path: String,
    dir_path: String,
) -> AppResult<()> {
    overrides_svc::remove_override(&app, &app, &rustup_path, &dir_path).await
}

/// List all overrides.
#[tauri::command]
pub async fn list_overrides(
    app: AppHandle,
    rustup_path: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<OverrideInfo>> {
    let parsing = state.config_cache.get_parsing(&*state.store);
    overrides_svc::list_overrides(&app, &parsing, &rustup_path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_override_list() {
        let output = "/home/user/project    nightly-x86_64-unknown-linux-gnu\n/home/user/other      stable-x86_64-unknown-linux-gnu";
        let result = parse_override_list(output, "no overrides");
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].path, "/home/user/project");
        assert_eq!(result[0].toolchain, "nightly-x86_64-unknown-linux-gnu");
    }

    #[test]
    fn test_parse_override_list_empty() {
        let output = "no overrides";
        let result = parse_override_list(output, "no overrides");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_override_list_blank() {
        let result = parse_override_list("", "no overrides");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_override_list_multiple_spaces() {
        let output = "/home/user/project      nightly-x86_64-unknown-linux-gnu";
        let result = parse_override_list(output, "no overrides");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].path, "/home/user/project");
        assert_eq!(result[0].toolchain, "nightly-x86_64-unknown-linux-gnu");
    }

    #[test]
    fn test_parse_override_list_windows_path() {
        let output = "C:\\Users\\dev\\project    stable-x86_64-pc-windows-msvc";
        let result = parse_override_list(output, "no overrides");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].path, "C:\\Users\\dev\\project");
    }

    #[test]
    fn test_parse_override_list_no_toolchain() {
        let output = "/some/path";
        let result = parse_override_list(output, "no overrides");
        assert!(result.is_empty());
    }
}
