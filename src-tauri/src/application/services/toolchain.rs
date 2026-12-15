//! Toolchain management use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::logging;
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier, QueryCachePort, StreamingRun};
use crate::domain::toolchain::constants::{channel as channel_consts, log_module, page_route};
use crate::domain::toolchain::entity::{EventsConfigValues, ParsingConfigValues, ToolchainInfo};
use crate::domain::toolchain::parsing;

/// List all installed toolchains via `rustup toolchain list`.
///
/// For toolchains with date-based names (e.g. `stable-2026-03-26-x86_64-pc-windows-msvc`),
/// the `display_name` field replaces the date with the actual rustc version number
/// (e.g. `stable-1.95.0-x86_64-pc-windows-msvc`).
pub async fn list_toolchains(
    runner: &dyn CommandRunner,
    cache: &dyn QueryCachePort,
    parsing_cfg: &ParsingConfigValues,
    rustup_path: &str,
) -> AppResult<Vec<ToolchainInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    let cache_key = format!("toolchain_list:{}", rustup_path);

    if let Some(cached_json) = cache.get(&cache_key)
        && let Ok(toolchains) = serde_json::from_str::<Vec<ToolchainInfo>>(&cached_json)
    {
        return Ok(toolchains);
    }

    let output = runner.run(rustup_path, &["toolchain", "list"], 30).await?;
    let mut toolchains = parsing::parse_toolchain_list(
        &output,
        &parsing_cfg.default_marker,
        &parsing_cfg.active_marker,
    )?;

    // Resolve version numbers via a single `rustup show` call instead of
    // N individual `rustup run <tc> rustc --version` calls (N+1 → 2 processes).
    let needs_versions = toolchains.iter().any(|tc| {
        parsing::toolchain_name_has_date(&tc.name)
            || (matches!(
                tc.channel.as_str(),
                channel_consts::STABLE | channel_consts::BETA | channel_consts::NIGHTLY
            ) && !tc.display_name.contains('.'))
    });

    if needs_versions && let Ok(show_output) = runner.run(rustup_path, &["show"], 30).await {
        let versions = parsing::parse_rustup_show_versions(&show_output);
        for tc in &mut toolchains {
            if let Some(version) = versions.get(&tc.name) {
                tc.display_name = parsing::build_display_name(&tc.name, version);
            }
        }
    }

    if let Ok(json) = serde_json::to_string(&toolchains) {
        cache.set(cache_key, json);
    }

    Ok(toolchains)
}

/// Install a toolchain with streaming output.
///
/// For stable/beta channels, `version` is preferred (e.g. `1.96.0`, `1.97.0-beta.1`).
/// When `version` equals the channel name itself (e.g. `"stable"` for stable channel),
/// falls back to `channel-date` format to install the specific historical version.
/// For nightly, `date` is used (e.g. `2026-03-26` → `nightly-2026-03-26`).
#[allow(clippy::too_many_arguments)]
pub async fn install_toolchain(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    rustup_path: &str,
    channel: &str,
    version: Option<&str>,
    date: Option<&str>,
) -> AppResult<()> {
    logging::logger().info(
        log_module::TOOLCHAIN,
        &format!(
            "install_toolchain requested: {} (version={:?}, date={:?})",
            channel, version, date
        ),
    );
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    let toolchain_name = if channel == channel_consts::NIGHTLY {
        if let Some(d) = date {
            format!("{channel}-{d}")
        } else {
            channel.to_string()
        }
    } else if let Some(v) = version {
        let v = v.split_whitespace().next().unwrap_or(v);
        if v == channel {
            if let Some(d) = date {
                format!("{channel}-{d}")
            } else {
                channel.to_string()
            }
        } else {
            v.to_string()
        }
    } else if let Some(d) = date {
        format!("{channel}-{d}")
    } else {
        channel.to_string()
    };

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
            args: &["toolchain", "install", &toolchain_name],
            locale_key,
            log_event: &events.install_log,
            finished_event: &events.install_finished,
            timeout_secs: 600,
            cancel: task,
        })
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
    cache.invalidate_all();

    match result {
        Ok(()) => {
            notifier.notify(
                Category::Install,
                Priority::High,
                NotificationKey::ToolchainInstalled,
                &[("channel", channel)],
                Some(page_route::TOOLCHAINS),
            );
            Ok(())
        }
        Err(e) => {
            notifier.notify(
                Category::Operation,
                Priority::High,
                NotificationKey::ToolchainInstallFailed,
                &[("channel", channel), ("error", &format!("{e}"))],
                Some(page_route::TOOLCHAINS),
            );
            Err(e)
        }
    }
}

/// Uninstall a toolchain.
pub async fn uninstall_toolchain(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    rustup_path: &str,
    name: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    runner
        .run(rustup_path, &["toolchain", "uninstall", name], 120)
        .await?;
    cache.invalidate_all();

    // ── Notification: toolchain uninstalled ──
    notifier.notify(
        Category::Install,
        Priority::Medium,
        NotificationKey::ToolchainUninstalled,
        &[("name", name)],
        Some(page_route::TOOLCHAINS),
    );

    Ok(())
}

/// Set the default toolchain.
pub async fn set_default_toolchain(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    rustup_path: &str,
    name: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    runner.run(rustup_path, &["default", name], 30).await?;
    cache.invalidate_all();

    // ── Notification: default toolchain changed ──
    notifier.notify(
        Category::Operation,
        Priority::Medium,
        NotificationKey::DefaultToolchainChanged,
        &[("name", name)],
        Some(page_route::TOOLCHAINS),
    );

    Ok(())
}
