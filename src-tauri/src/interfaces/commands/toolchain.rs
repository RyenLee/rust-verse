//! Toolchain management commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::toolchain`.

use tauri::{AppHandle, State};

use crate::application::services::toolchain as toolchain_svc;
use crate::domain::error::AppResult;
use crate::infrastructure::logger;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::ToolchainInfo;
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::{parse_channel_from_name, parse_toolchain_list};

/// List all installed toolchains via `rustup toolchain list`.
#[tauri::command]
pub async fn list_toolchains(
    app: AppHandle,
    rustup_path: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<ToolchainInfo>> {
    logger::logger().log_request("list_toolchains", &format!("rustup_path={:?}", rustup_path));
    let parsing = state.config_cache.get_parsing(&*state.store);
    toolchain_svc::list_toolchains(&app, &*state.query_cache, &parsing, &rustup_path).await
}

/// Install a toolchain with streaming output.
#[tauri::command]
pub async fn install_toolchain(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    channel: String,
    version: Option<String>,
    date: Option<String>,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    toolchain_svc::install_toolchain(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        &rustup_path,
        &channel,
        version.as_deref(),
        date.as_deref(),
    )
    .await
}

/// Uninstall a toolchain.
#[tauri::command]
pub async fn uninstall_toolchain(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    name: String,
) -> AppResult<()> {
    toolchain_svc::uninstall_toolchain(&app, &app, &*state.query_cache, &rustup_path, &name).await
}

/// Set the default toolchain.
#[tauri::command]
pub async fn set_default_toolchain(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    name: String,
) -> AppResult<()> {
    toolchain_svc::set_default_toolchain(&app, &app, &*state.query_cache, &rustup_path, &name).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_toolchain_list_default() {
        let output = "stable-x86_64-pc-windows-msvc (default)\nnightly-x86_64-pc-windows-msvc";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].name, "stable-x86_64-pc-windows-msvc");
        assert!(result[0].is_default);
        assert!(!result[0].is_active);
        assert_eq!(result[0].channel, "stable");
        assert_eq!(result[1].channel, "nightly");
        assert!(!result[1].is_default);
    }

    #[test]
    fn test_parse_toolchain_list_active_default() {
        let output =
            "stable-x86_64-pc-windows-msvc (active, default)\nnightly-x86_64-pc-windows-msvc";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert_eq!(result[0].name, "stable-x86_64-pc-windows-msvc");
        assert!(result[0].is_default);
        assert!(!result[0].is_active);
    }

    #[test]
    fn test_parse_toolchain_list_active() {
        let output = "stable-x86_64-pc-windows-msvc\nnightly-x86_64-pc-windows-msvc (active)";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert!(result[1].is_active);
    }

    #[test]
    fn test_parse_toolchain_list_version() {
        let output = "1.75.0-x86_64-pc-windows-msvc";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert_eq!(result[0].channel, "1.75.0");
    }

    #[test]
    fn test_parse_toolchain_list_empty() {
        let result = parse_toolchain_list("", "(default)", "(active)").unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_channel_nightly_date() {
        let channel = parse_channel_from_name("nightly-2024-01-01-x86_64-pc-windows-msvc");
        assert_eq!(channel, "nightly");
    }

    #[test]
    fn test_parse_toolchain_list_with_override() {
        let output = "stable-x86_64-pc-windows-msvc (default)\nnightly-x86_64-pc-windows-msvc (active) (override)";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert_eq!(result.len(), 2);
        assert!(result[0].is_default);
        assert!(result[1].is_active);
    }

    #[test]
    fn test_parse_toolchain_list_whitespace() {
        let output = "  stable-x86_64-pc-windows-msvc (default)  \n  beta-x86_64-pc-windows-msvc  ";
        let result = parse_toolchain_list(output, "(default)", "(active)").unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].name, "stable-x86_64-pc-windows-msvc");
        assert_eq!(result[1].channel, "beta");
    }

    #[test]
    fn test_parse_channel_custom() {
        let channel = parse_channel_from_name("custom-toolchain-name");
        assert_eq!(channel, "custom");
    }
}
