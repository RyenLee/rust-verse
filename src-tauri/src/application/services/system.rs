//! System management use cases.

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::CommandRunner;
use crate::domain::toolchain::constants::error_pattern;
#[cfg(target_os = "windows")]
use crate::domain::toolchain::constants::system_binary;
use crate::domain::toolchain::parsing;

/// Invalidate the shared query cache (after terminal reinitialization).
pub fn invalidate_query_cache(cache: &dyn crate::domain::ports::QueryCachePort) {
    cache.invalidate_all();
}

/// Invalidate the cached mirror environment (after env/registry changes).
pub fn invalidate_mirror_env_cache(runner: &dyn CommandRunner) {
    runner.invalidate_mirror_env_cache();
}

/// Uninstall rustup via `rustup self uninstall`.
pub async fn uninstall_rustup(runner: &dyn CommandRunner, rustup: &str) -> AppResult<String> {
    parsing::validate_rust_binary(rustup).map_err(AppError::Command)?;

    let result = runner.run(rustup, &["self", "uninstall", "-y"], 120).await;
    match result {
        Ok(output) => Ok(output),
        Err(e) => {
            let err_msg = format!("{e}");
            let is_locked = err_msg.contains(error_pattern::OS_ERROR_32)
                || err_msg.contains(error_pattern::BEING_USED)
                || err_msg.contains(error_pattern::ANOTHER_PROGRAM);
            let is_access_denied = err_msg.contains(error_pattern::OS_ERROR_5)
                || err_msg.contains(error_pattern::ACCESS_DENIED_CN);

            if is_locked || is_access_denied {
                #[cfg(target_os = "windows")]
                if is_access_denied {
                    let elevated = try_elevated_uninstall(runner, rustup).await;
                    match elevated {
                        Ok(()) => {
                            return Ok("Elevated uninstall completed.".to_string());
                        }
                        Err(_) => {
                            return Err(AppError::Command(
                                "Failed to uninstall rustup. Please close all Rust-related programs (VS Code, terminal, cargo, rust-analyzer, etc.) and try again.".to_string(),
                            ));
                        }
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    return Err(AppError::Command(
                        "Failed to uninstall rustup. Please close all Rust-related programs (editors, terminals, cargo processes, etc.) and try again.".to_string(),
                    ));
                }
                #[cfg(target_os = "windows")]
                {
                    Err(AppError::Command(
                        "Failed to uninstall rustup. Please close all Rust-related programs (VS Code, terminal, cargo, rust-analyzer, etc.) and try again.".to_string(),
                    ))
                }
            } else {
                Err(e)
            }
        }
    }
}

#[cfg(target_os = "windows")]
async fn try_elevated_uninstall(runner: &dyn CommandRunner, rustup: &str) -> Result<(), String> {
    let temp_dir = std::env::temp_dir().join("rustverse-elevated-uninstall");
    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("failed to create temp dir: {e}"))?;

    let script_path = temp_dir.join("uninstall.ps1");
    let script_content = format!(
        "$rustupPath = '{escaped}'\nStart-Process -FilePath $rustupPath -ArgumentList 'self','uninstall','-y' -Verb RunAs -Wait",
        escaped = rustup.replace("'", "''")
    );
    std::fs::write(&script_path, &script_content)
        .map_err(|e| format!("failed to write script: {e}"))?;

    // No timeout: the elevated flow waits on the user's UAC confirmation.
    let script_str = script_path.to_string_lossy().to_string();
    let result = runner
        .run_no_timeout(
            system_binary::POWERSHELL,
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script_str,
            ],
        )
        .await;

    let _ = std::fs::remove_file(&script_path);
    let _ = std::fs::remove_dir(&temp_dir);

    result
        .map(|_| ())
        .map_err(|e| format!("elevated uninstall failed: {e}"))
}
