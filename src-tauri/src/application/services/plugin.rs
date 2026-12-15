//! Cargo plugin management use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier, StreamingRun};
use crate::domain::toolchain::entity::{
    CargoPluginInfo, EventsConfigValues, ParsingConfigValues, SearchResult,
};
use crate::domain::toolchain::parsing;

/// List installed cargo plugins.
pub async fn list_cargo_plugins(
    runner: &dyn CommandRunner,
    parsing_cfg: &ParsingConfigValues,
    cargo_path: &str,
    official_names: &[String],
) -> AppResult<Vec<CargoPluginInfo>> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;
    let output = runner.run(cargo_path, &["install", "--list"], 30).await?;
    Ok(parsing::parse_cargo_plugin_list(
        &output,
        &parsing_cfg.cargo_prefix,
        official_names,
    ))
}

/// Install a cargo plugin with streaming output.
#[allow(clippy::too_many_arguments)]
pub async fn install_plugin(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    cargo_path: &str,
    crate_name: &str,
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
            args: &["install", crate_name],
            locale_key,
            log_event: &events.plugin_install_log,
            finished_event: &events.plugin_install_finished,
            timeout_secs: 600,
            cancel: task,
        })
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;

    match result {
        Ok(()) => {
            notifier.notify(
                Category::Install,
                Priority::Low,
                NotificationKey::PluginInstalled,
                &[("name", crate_name)],
                Some("/plugins"),
            );
            Ok(())
        }
        Err(e) => {
            notifier.notify(
                Category::Operation,
                Priority::Low,
                NotificationKey::PluginInstallFailed,
                &[("name", crate_name), ("error", &format!("{e}"))],
                Some("/plugins"),
            );
            Err(e)
        }
    }
}

/// Update a cargo plugin to the latest version.
#[allow(clippy::too_many_arguments)]
pub async fn update_plugin(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    cargo_path: &str,
    crate_name: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;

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
            args: &["install", "--force", crate_name],
            locale_key,
            log_event: &events.plugin_install_log,
            finished_event: &events.plugin_install_finished,
            timeout_secs: 600,
            cancel: task,
        })
        .await;

    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;

    match result {
        Ok(()) => {
            notifier.notify(
                Category::Update,
                Priority::Low,
                NotificationKey::PluginUpdated,
                &[("name", crate_name)],
                Some("/plugins"),
            );
            Ok(())
        }
        Err(e) => {
            notifier.notify(
                Category::Operation,
                Priority::Low,
                NotificationKey::PluginUpdateFailed,
                &[("name", crate_name), ("error", &format!("{e}"))],
                Some("/plugins"),
            );
            Err(e)
        }
    }
}

/// Check for updates for installed plugins.
pub async fn check_plugin_updates(
    runner: &dyn CommandRunner,
    cargo_path: &str,
    plugins: Vec<(String, String)>,
    search_timeout_secs: u64,
) -> AppResult<Vec<(String, bool)>> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;

    let mut results = Vec::new();
    for (crate_name, installed_version) in plugins {
        let output = match runner
            .run(
                cargo_path,
                &["search", "--registry", "crates-io", &crate_name],
                search_timeout_secs,
            )
            .await
        {
            Ok(o) => o,
            Err(_) => {
                results.push((crate_name, false));
                continue;
            }
        };

        let search_results = parsing::parse_search_results(&output);
        let has_update = match search_results.into_iter().find(|r| r.name == crate_name) {
            Some(result) => {
                let installed = match semver::Version::parse(&installed_version) {
                    Ok(v) => v,
                    Err(_) => {
                        results.push((crate_name, false));
                        continue;
                    }
                };
                let latest = match semver::Version::parse(&result.version) {
                    Ok(v) => v,
                    Err(_) => {
                        results.push((crate_name, false));
                        continue;
                    }
                };
                latest > installed
            }
            None => false,
        };

        results.push((crate_name, has_update));
    }

    Ok(results)
}

/// Uninstall a cargo plugin.
pub async fn uninstall_plugin(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cargo_path: &str,
    crate_name: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;
    runner
        .run(cargo_path, &["uninstall", crate_name], 120)
        .await?;

    // ── Notification: plugin uninstalled ──
    notifier.notify(
        Category::Install,
        Priority::Low,
        NotificationKey::PluginUninstalled,
        &[("name", crate_name)],
        Some("/plugins"),
    );

    Ok(())
}

/// Search for cargo plugins using `cargo search`.
pub async fn search_plugins(
    runner: &dyn CommandRunner,
    cargo_path: &str,
    query: &str,
    search_timeout_secs: u64,
) -> AppResult<Vec<SearchResult>> {
    parsing::validate_rust_binary(cargo_path).map_err(AppError::Command)?;
    let output = runner
        .run(
            cargo_path,
            &["search", "--registry", "crates-io", query],
            search_timeout_secs,
        )
        .await?;
    Ok(parsing::parse_search_results(&output))
}
