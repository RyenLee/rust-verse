//! Component management commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::component`.

use tauri::{AppHandle, State};

use crate::application::services::component as component_svc;
use crate::domain::error::AppResult;
use crate::state::AppState;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::ComponentInfo;
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::parse_component_list;

/// List components for a toolchain.
#[tauri::command]
pub async fn list_components(
    app: AppHandle,
    rustup_path: String,
    toolchain: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<ComponentInfo>> {
    let parsing = state.config_cache.get_parsing(&*state.store);
    component_svc::list_components(
        &app,
        &*state.query_cache,
        &parsing,
        &rustup_path,
        &toolchain,
    )
    .await
}

/// Add a component to a toolchain.
#[tauri::command]
pub async fn add_component(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    toolchain: String,
    component: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    component_svc::add_component(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        &rustup_path,
        &toolchain,
        &component,
    )
    .await
}

/// Remove a component from a toolchain.
#[tauri::command]
pub async fn remove_component(
    app: AppHandle,
    state: State<'_, AppState>,
    rustup_path: String,
    toolchain: String,
    component: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    component_svc::remove_component(
        &app,
        &app,
        &*state.query_cache,
        &state.task_state,
        &events,
        &locale_key,
        &rustup_path,
        &toolchain,
        &component,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_component_list() {
        let output = "rustfmt (installed)\nclippy (installed)\nrls\nrust-analysis";
        let result = parse_component_list(output, "(installed)");
        assert_eq!(result.len(), 4);
        assert_eq!(result[0].name, "rustfmt");
        assert!(result[0].installed);
        assert_eq!(result[2].name, "rls");
        assert!(!result[2].installed);
    }

    #[test]
    fn test_parse_component_list_empty() {
        let result = parse_component_list("", "(installed)");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_component_list_with_toolchain_suffix() {
        let output = "rustfmt-x86_64-pc-windows-msvc (installed)\nclippy-x86_64-pc-windows-msvc";
        let result = parse_component_list(output, "(installed)");
        assert_eq!(result.len(), 2);
        assert!(result[0].installed);
        assert!(!result[1].installed);
    }

    #[test]
    fn test_parse_component_list_whitespace() {
        let output = "  rustfmt (installed)  \n  rls  ";
        let result = parse_component_list(output, "(installed)");
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].name, "rustfmt");
        assert_eq!(result[1].name, "rls");
    }
}
