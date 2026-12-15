//! Mirror management commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::mirror`.

use tauri::{AppHandle, State};

use crate::application::services::mirror as mirror_svc;
use crate::domain::error::AppResult;
use crate::state::AppState;

// Re-export for backward compatibility
#[allow(unused_imports)]
pub use crate::domain::mirror::mirror::{validate_best_mode, validate_mirror_name};
#[allow(unused_imports)]
pub use crate::domain::toolchain::entity::{CrmTestResult, MirrorInfo, MirrorLatency};
#[allow(unused_imports)]
pub use crate::domain::toolchain::parsing::{parse_mirror_list, parse_test_results};

/// Check whether crm is installed and functional by running `crm version`.
#[tauri::command]
pub async fn check_crm_installed(app: AppHandle) -> AppResult<bool> {
    mirror_svc::check_crm_installed(&app).await
}

/// Install crm via `cargo install crm` with streaming output.
#[tauri::command]
pub async fn install_crm(
    app: AppHandle,
    state: State<'_, AppState>,
    cargo_path: String,
) -> AppResult<()> {
    let events = state.config_cache.get_events(&*state.store);
    let locale_key = state.config_cache.get_locale(&*state.store);
    mirror_svc::install_crm(
        &app,
        &app,
        &state.task_state,
        &events,
        &locale_key,
        &cargo_path,
    )
    .await
}

/// List available mirrors from `crm list`.
#[tauri::command]
pub async fn crm_list(app: AppHandle) -> AppResult<Vec<MirrorInfo>> {
    mirror_svc::crm_list(&app).await
}

/// Get the currently active mirror name from `crm current`.
#[tauri::command]
pub async fn crm_current(app: AppHandle) -> AppResult<String> {
    mirror_svc::crm_current(&app).await
}

/// Get the installed crm version.
#[tauri::command]
pub async fn crm_version(app: AppHandle) -> AppResult<String> {
    mirror_svc::crm_version(&app).await
}

/// Switch to a specific mirror using `crm use <name>`.
#[tauri::command]
pub async fn crm_use(app: AppHandle, name: String) -> AppResult<()> {
    mirror_svc::crm_use(&app, &app, &name).await
}

/// Auto-select the best mirror using `crm best [mode]`.
#[tauri::command]
pub async fn crm_best(app: AppHandle, mode: String) -> AppResult<()> {
    mirror_svc::crm_best(&app, &app, &mode).await
}

/// Restore the default official registry using `crm default`.
#[tauri::command]
pub async fn crm_default(app: AppHandle) -> AppResult<()> {
    mirror_svc::crm_default(&app, &app).await
}

/// Test mirror latency using `crm test [name]`.
#[tauri::command]
pub async fn crm_test(app: AppHandle, name: Option<String>) -> AppResult<CrmTestResult> {
    mirror_svc::crm_test(&app, name.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_mirror_list() {
        let output = "  rsproxy         - `https://rsproxy.cn/crates.io-index`\n * rsproxy-sparse - sparse+`https://rsproxy.cn/index/`\n  ustc            - `https://mirrors.ustc.edu.cn/crates.io-index`\n  tuna            - `https://mirrors.tuna.tsinghua.edu.cn/git/crates.io-index.git`";
        let result = parse_mirror_list(output);
        assert_eq!(result.len(), 4);
        assert_eq!(result[0].name, "rsproxy");
        assert_eq!(result[0].mirror_type, "other");
        assert!(!result[0].is_current);
        assert_eq!(result[1].name, "rsproxy-sparse");
        assert_eq!(result[1].mirror_type, "sparse");
        assert!(result[1].is_current);
        assert_eq!(result[2].name, "ustc");
        assert_eq!(result[2].mirror_type, "other");
        assert_eq!(result[3].name, "tuna");
        assert_eq!(result[3].mirror_type, "git");
    }

    #[test]
    fn test_parse_mirror_list_empty() {
        let result = parse_mirror_list("");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_test_results() {
        let output = "网络连接延迟:\n    tuna            -- failed\n    bfsu            -- 96 ms\n  * sjtu-sparse     -- 194 ms\n\n软件包下载延迟:\n    ustc            -- failed\n    sjtu            -- 456 ms";
        let result = parse_test_results(output);
        assert_eq!(result.latencies.len(), 5);
        let tuna = result.latencies.iter().find(|l| l.name == "tuna").unwrap();
        assert!(tuna.network_ms.is_none());
        let bfsu = result.latencies.iter().find(|l| l.name == "bfsu").unwrap();
        assert_eq!(bfsu.network_ms, Some(96));
    }

    #[test]
    fn test_validate_mirror_name() {
        assert!(validate_mirror_name("sjtu").is_ok());
        assert!(validate_mirror_name("rsproxy-sparse").is_ok());
        assert!(validate_mirror_name("my_mirror").is_ok());
        assert!(validate_mirror_name("").is_err());
        assert!(validate_mirror_name("bad name").is_err());
        assert!(validate_mirror_name("rm -rf /").is_err());
    }

    #[test]
    fn test_validate_best_mode() {
        assert!(validate_best_mode("").is_ok());
        assert!(validate_best_mode("git").is_ok());
        assert!(validate_best_mode("sparse").is_ok());
        assert!(validate_best_mode("git-download").is_ok());
        assert!(validate_best_mode("sparse-download").is_ok());
        assert!(validate_best_mode("invalid").is_err());
    }
}
