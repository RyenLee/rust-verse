//! Mirror (crm) management use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::mirror::mirror;
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier, StreamingRun};
use crate::domain::toolchain::constants::{page_route, system_binary};
use crate::domain::toolchain::entity::{CrmTestResult, EventsConfigValues, MirrorInfo};
use crate::domain::toolchain::parsing;

/// Check whether crm is installed and functional by running `crm version`.
pub async fn check_crm_installed(runner: &dyn CommandRunner) -> AppResult<bool> {
    match runner.run(system_binary::CRM, &["version"], 10).await {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}

/// Install crm via `cargo install crm` with streaming output.
#[allow(clippy::too_many_arguments)]
pub async fn install_crm(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    cargo_path: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;

    // ── Set running flag & reset cancel flag ──
    {
        let mut running = task.running.lock().unwrap_or_else(|e| e.into_inner());
        if *running {
            return Err(AppError::Command(
                "Another installation or update task is already in progress.".to_string(),
            ));
        }
        *running = true;
    }
    task.cancel_flag
        .store(false, std::sync::atomic::Ordering::SeqCst);

    let result = runner
        .run_streaming(StreamingRun {
            program: cargo_path,
            args: &["install", "crm"],
            locale_key,
            log_event: &events.plugin_install_log,
            finished_event: &events.plugin_install_finished,
            timeout_secs: 600,
            cancel: task,
        })
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;

    result?;

    // ── Notification: crm installed ──
    notifier.notify(
        Category::Install,
        Priority::Medium,
        NotificationKey::CrmInstalled,
        &[],
        Some(page_route::MIRRORS),
    );

    Ok(())
}

/// List available mirrors from `crm list`.
pub async fn crm_list(runner: &dyn CommandRunner) -> AppResult<Vec<MirrorInfo>> {
    let output = runner.run(system_binary::CRM, &["list"], 30).await?;
    Ok(parsing::parse_mirror_list(&output))
}

/// Get the currently active mirror name from `crm current`.
pub async fn crm_current(runner: &dyn CommandRunner) -> AppResult<String> {
    let output = runner.run(system_binary::CRM, &["current"], 15).await?;
    Ok(output.trim().to_string())
}

/// Get the installed crm version.
pub async fn crm_version(runner: &dyn CommandRunner) -> AppResult<String> {
    let output = runner.run(system_binary::CRM, &["version"], 15).await?;
    Ok(output.trim().to_string())
}

/// Switch to a specific mirror using `crm use <name>`.
pub async fn crm_use(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    name: &str,
) -> AppResult<()> {
    mirror::validate_mirror_name(name)?;
    runner.run(system_binary::CRM, &["use", name], 30).await?;

    notifier.notify(
        Category::Operation,
        Priority::Medium,
        NotificationKey::MirrorSwitched,
        &[("name", name)],
        Some(page_route::MIRRORS),
    );

    Ok(())
}

/// Auto-select the best mirror using `crm best [mode]`.
pub async fn crm_best(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    mode: &str,
) -> AppResult<()> {
    mirror::validate_best_mode(mode)?;
    let args = if mode.is_empty() {
        vec!["best"]
    } else {
        vec!["best", mode]
    };
    runner.run(system_binary::CRM, &args, 120).await?;

    let mode_str = if mode.is_empty() { "default" } else { mode };
    notifier.notify(
        Category::Operation,
        Priority::Medium,
        NotificationKey::MirrorBest,
        &[("mode", mode_str)],
        Some(page_route::MIRRORS),
    );

    Ok(())
}

/// Restore the default official registry using `crm default`.
pub async fn crm_default(runner: &dyn CommandRunner, notifier: &dyn Notifier) -> AppResult<()> {
    runner.run(system_binary::CRM, &["default"], 30).await?;

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::MirrorReset,
        &[],
        Some(page_route::MIRRORS),
    );

    Ok(())
}

/// Test mirror latency using `crm test [name]`.
pub async fn crm_test(runner: &dyn CommandRunner, name: Option<&str>) -> AppResult<CrmTestResult> {
    if let Some(n) = name {
        mirror::validate_mirror_name(n)?;
    }
    let args = match name {
        Some(n) => vec!["test", n],
        None => vec!["test"],
    };
    let output = runner.run(system_binary::CRM, &args, 120).await?;
    Ok(parsing::parse_test_results(&output))
}
