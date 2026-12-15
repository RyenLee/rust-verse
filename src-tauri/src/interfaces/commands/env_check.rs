//! Environment check commands — thin forwarding layer.

use crate::application::env_check as env_check_svc;
use crate::domain::toolchain::constants::env_check_event;
use crate::infrastructure::db;
use crate::state::AppState;
use tauri::Emitter;

// Re-export for backward compatibility
pub use crate::domain::toolchain::entity::{EnvCheck, VersionInfo};

/// Check if the Rust toolchain environment is available.
#[tauri::command]
pub async fn check_env(
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<EnvCheck, String> {
    let (rustup, cargo) = db::get_binaries_config(&*state.store);
    let (cargo_home, rustup_home) = crate::infrastructure::system::env::resolve_rust_homes();

    // Tauri event side-effect injected into the application layer.
    let emit = |msg: &str| {
        let _ = app.emit(env_check_event::LOG_EVENT, msg);
    };
    let find = crate::infrastructure::system::find_binary;

    env_check_svc::perform_env_check(
        &app,
        &app,
        &emit,
        &find,
        &rustup,
        &cargo,
        cargo_home,
        rustup_home,
    )
    .await
}

/// Get rustup and cargo version strings.
#[tauri::command]
pub async fn get_versions(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<VersionInfo, String> {
    let (rustup, cargo) = db::get_binaries_config(&*state.store);
    Ok(env_check_svc::get_versions(&app, &rustup, &cargo).await)
}
