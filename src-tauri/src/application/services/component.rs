//! Component management use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier, QueryCachePort, StreamingRun};
use crate::domain::toolchain::constants::page_route;
use crate::domain::toolchain::entity::{ComponentInfo, EventsConfigValues, ParsingConfigValues};
use crate::domain::toolchain::parsing;

/// List components for a toolchain.
pub async fn list_components(
    runner: &dyn CommandRunner,
    cache: &dyn QueryCachePort,
    parsing_cfg: &ParsingConfigValues,
    rustup_path: &str,
    toolchain: &str,
) -> AppResult<Vec<ComponentInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    let cache_key = format!("component_list:{}:{}", rustup_path, toolchain);
    if let Some(cached_json) = cache.get(&cache_key)
        && let Ok(components) = serde_json::from_str::<Vec<ComponentInfo>>(&cached_json)
    {
        return Ok(components);
    }

    let output = runner
        .run(
            rustup_path,
            &["component", "list", "--toolchain", toolchain],
            30,
        )
        .await?;
    let components = parsing::parse_component_list(&output, &parsing_cfg.installed_marker);

    if let Ok(json) = serde_json::to_string(&components) {
        cache.set(cache_key, json);
    }

    Ok(components)
}

/// Add a component to a toolchain.
#[allow(clippy::too_many_arguments)]
pub async fn add_component(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    rustup_path: &str,
    toolchain: &str,
    component: &str,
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
            args: &["component", "add", component, "--toolchain", toolchain],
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
        NotificationKey::ComponentAdded,
        &[("name", component), ("toolchain", toolchain)],
        Some(page_route::COMPONENTS),
    );

    Ok(())
}

/// Remove a component from a toolchain.
#[allow(clippy::too_many_arguments)]
pub async fn remove_component(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    rustup_path: &str,
    toolchain: &str,
    component: &str,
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
            args: &["component", "remove", component, "--toolchain", toolchain],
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
        NotificationKey::ComponentRemoved,
        &[("name", component), ("toolchain", toolchain)],
        Some(page_route::COMPONENTS),
    );

    Ok(())
}
