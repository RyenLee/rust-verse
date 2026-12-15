//! Target management use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier, QueryCachePort, StreamingRun};
use crate::domain::toolchain::entity::{EventsConfigValues, ParsingConfigValues, TargetInfo};
use crate::domain::toolchain::parsing;

/// List targets for a toolchain.
pub async fn list_targets(
    runner: &dyn CommandRunner,
    cache: &dyn QueryCachePort,
    parsing_cfg: &ParsingConfigValues,
    rustup_path: &str,
    toolchain: &str,
) -> AppResult<Vec<TargetInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    let cache_key = format!("target_list:{}:{}", rustup_path, toolchain);
    if let Some(cached_json) = cache.get(&cache_key)
        && let Ok(targets) = serde_json::from_str::<Vec<TargetInfo>>(&cached_json)
    {
        return Ok(targets);
    }

    let output = match runner
        .run(
            rustup_path,
            &["target", "list", "--toolchain", toolchain],
            30,
        )
        .await
    {
        Ok(out) => out,
        Err(AppError::Command(msg)) => {
            let lower = msg.to_lowercase();
            if lower.contains("missing manifest") {
                return Err(AppError::Command(format!(
                    "Toolchain '{toolchain}' is corrupted or incomplete. \
                    Please reinstall it via 'rustup toolchain uninstall {toolchain}' then 'rustup toolchain install {toolchain}'."
                )));
            }
            return Err(AppError::Command(msg));
        }
        Err(e) => return Err(e),
    };
    let targets = parsing::parse_target_list(
        &output,
        &parsing_cfg.installed_marker,
        &parsing_cfg.default_marker,
    );

    if let Ok(json) = serde_json::to_string(&targets) {
        cache.set(cache_key, json);
    }

    Ok(targets)
}

/// Add a target to a toolchain.
#[allow(clippy::too_many_arguments)]
pub async fn add_target(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    rustup_path: &str,
    toolchain: &str,
    target: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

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
            program: rustup_path,
            args: &["target", "add", target, "--toolchain", toolchain],
            locale_key,
            log_event: &events.install_log,
            finished_event: &events.install_finished,
            timeout_secs: 120,
            cancel: task,
        })
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
    cache.invalidate_all();

    result?;

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::TargetAdded,
        &[("name", target), ("toolchain", toolchain)],
        Some("/targets"),
    );

    Ok(())
}

/// Remove a target from a toolchain.
#[allow(clippy::too_many_arguments)]
pub async fn remove_target(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    rustup_path: &str,
    toolchain: &str,
    target: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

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
            program: rustup_path,
            args: &["target", "remove", target, "--toolchain", toolchain],
            locale_key,
            log_event: &events.install_log,
            finished_event: &events.install_finished,
            timeout_secs: 60,
            cancel: task,
        })
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
    cache.invalidate_all();

    result?;

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::TargetRemoved,
        &[("name", target), ("toolchain", toolchain)],
        Some("/targets"),
    );

    Ok(())
}
