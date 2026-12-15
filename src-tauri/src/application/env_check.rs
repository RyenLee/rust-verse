//! Environment check business logic.
//!
//! Core env check routines separated from Tauri command concerns.
//!
//! Layering: this module depends only on domain ports (`CommandRunner`,
//! `Notifier`, logging); it must not depend on `tauri` or `infrastructure`.
//! The frontend event emitter and the binary locator are injected as
//! callbacks by the interfaces layer.

use std::path::PathBuf;

use crate::domain::error::{AppError, AppResult};
use crate::domain::logging;
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::CommandRunner;
use crate::domain::toolchain::constants::{env_check_event, page_route};
use crate::domain::toolchain::entity::EnvCheck;

/// Callback that forwards a log line to the frontend event bus.
pub type EmitFn<'a> = &'a (dyn Fn(&str) + Sync);

/// Callback that resolves a binary name to a full path (infrastructure concern).
pub type FindBinaryFn<'a> = &'a (dyn Fn(&str) -> AppResult<PathBuf> + Sync);

/// Emit a log event to both the frontend and the log file.
pub fn emit_log(emit: EmitFn<'_>, msg: &str) {
    emit(msg);
    logging::logger().info(env_check_event::LOG_MODULE, msg);
}

/// Check rustup/cargo by running `<binary> --version` with a 10s timeout.
pub async fn check_rustup(
    runner: &dyn CommandRunner,
    emit: EmitFn<'_>,
    find_binary: FindBinaryFn<'_>,
    binary_name: &str,
) -> (bool, Option<String>) {
    emit_log(emit, &format!("Searching for {}...", binary_name));

    let full_path = match find_binary(binary_name) {
        Ok(path) => {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && stem != binary_name
            {
                emit_log(
                    emit,
                    &format!(
                        "Found binary at {} but stem '{}' does not match expected '{}', skipping",
                        path.display(),
                        stem,
                        binary_name
                    ),
                );
                return (
                    false,
                    Some(format!(
                        "binary name mismatch: expected '{binary_name}', found '{stem}'"
                    )),
                );
            }
            emit_log(
                emit,
                &format!("Found {} at {}", binary_name, path.display()),
            );
            path
        }
        Err(e) => {
            emit_log(emit, &format!("{} not found: {}", binary_name, e));
            return (false, None);
        }
    };

    emit_log(emit, &format!("Running {} --version...", binary_name));

    let path_str = full_path.to_string_lossy().to_string();
    match runner.run(&path_str, &["--version"], 10).await {
        Ok(version) => {
            emit_log(
                emit,
                &format!(
                    "{} version: {}",
                    binary_name,
                    version.lines().next().unwrap_or(&version)
                ),
            );
            if let Some(parent) = full_path.parent() {
                let dir = parent.to_string_lossy().to_string();
                let current_path = std::env::var("PATH").unwrap_or_default();
                let separator = if cfg!(windows) { ";" } else { ":" };
                let in_path = current_path
                    .split(separator)
                    .any(|p| p.eq_ignore_ascii_case(&dir));
                if !in_path {
                    let new_path = format!("{}{}{}", dir, separator, current_path);
                    unsafe {
                        std::env::set_var("PATH", &new_path);
                    }
                    emit_log(emit, &format!("Added {} to PATH", dir));
                }
            }
            (true, None)
        }
        Err(e) => {
            let msg = match &e {
                AppError::Timeout(_) => format!("{} --version timed out (10s)", binary_name),
                other => other.to_string(),
            };
            emit_log(emit, &format!("{} failed: {}", binary_name, msg));
            (false, Some(msg))
        }
    }
}

/// Get rustup and cargo version strings via `<binary> --version`.
pub async fn get_versions(
    runner: &dyn CommandRunner,
    rustup: &str,
    cargo: &str,
) -> crate::domain::toolchain::entity::VersionInfo {
    let rustup_version = runner
        .run(rustup, &["--version"], 30)
        .await
        .ok()
        .map(|s| s.lines().next().unwrap_or(&s).to_string());
    let cargo_version = runner
        .run(cargo, &["--version"], 30)
        .await
        .ok()
        .map(|s| s.lines().next().unwrap_or(&s).to_string());
    crate::domain::toolchain::entity::VersionInfo {
        rustup_version,
        cargo_version,
    }
}

/// Notify that the environment check failed.
pub fn notify_env_check_failed(
    notifier: &dyn crate::domain::ports::Notifier,
    rustup_installed: bool,
    cargo_installed: bool,
) {
    notifier.notify(
        Category::Operation,
        Priority::High,
        NotificationKey::EnvCheckFailed,
        &[
            ("rustup", if rustup_installed { "OK" } else { "NOT FOUND" }),
            ("cargo", if cargo_installed { "OK" } else { "NOT FOUND" }),
        ],
        Some(page_route::ROOT),
    );
}

/// Run the full environment check: locate and probe rustup and cargo,
/// emitting progress logs and raising a notification on failure.
#[allow(clippy::too_many_arguments)]
pub async fn perform_env_check(
    runner: &dyn CommandRunner,
    notifier: &dyn crate::domain::ports::Notifier,
    emit: EmitFn<'_>,
    find: FindBinaryFn<'_>,
    rustup: &str,
    cargo: &str,
    cargo_home: Option<String>,
    rustup_home: Option<String>,
) -> Result<EnvCheck, String> {
    emit_log(emit, "Environment check started...");

    emit_log(emit, "--- Checking rustup ---");
    let (rustup_installed, rustup_error) = check_rustup(runner, emit, find, rustup).await;

    emit_log(emit, "--- Checking cargo ---");
    let (cargo_installed, cargo_error) = check_rustup(runner, emit, find, cargo).await;

    let both_ok = rustup_installed && cargo_installed;
    if both_ok {
        emit_log(
            emit,
            "Environment check passed: both rustup and cargo are available.",
        );
    } else {
        emit_log(
            emit,
            &format!(
                "Environment check failed: rustup={}, cargo={}",
                rustup_installed, cargo_installed
            ),
        );

        notify_env_check_failed(notifier, rustup_installed, cargo_installed);
    }

    Ok(EnvCheck {
        rustup_installed,
        cargo_installed,
        rustup_error,
        cargo_error,
        cargo_home,
        rustup_home,
    })
}
