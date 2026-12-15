//! Toolchain override use cases.

use crate::domain::error::{AppError, AppResult};
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{CommandRunner, Notifier};
use crate::domain::toolchain::entity::{OverrideInfo, ParsingConfigValues};
use crate::domain::toolchain::parsing;

/// Get the override for a specific directory.
pub async fn get_override(
    runner: &dyn CommandRunner,
    parsing_cfg: &ParsingConfigValues,
    rustup_path: &str,
    dir_path: &str,
) -> AppResult<Option<OverrideInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    let output = runner.run(rustup_path, &["override", "list"], 30).await?;
    let override_info = parsing::parse_override_list(&output, &parsing_cfg.no_overrides)
        .into_iter()
        .find(|o| o.path == dir_path);
    Ok(override_info)
}

/// Set a toolchain override for a directory.
pub async fn set_override(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    rustup_path: &str,
    dir_path: &str,
    toolchain: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    validate_dir_path(dir_path)?;
    runner
        .run_with_cwd(rustup_path, &["override", "set", toolchain], dir_path, 60)
        .await?;

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::OverrideSet,
        &[("toolchain", toolchain), ("path", dir_path)],
        Some("/overrides"),
    );

    Ok(())
}

/// Remove a toolchain override for a directory.
pub async fn remove_override(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    rustup_path: &str,
    dir_path: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    validate_dir_path(dir_path)?;
    runner
        .run_with_cwd(rustup_path, &["override", "unset"], dir_path, 60)
        .await?;

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::OverrideRemoved,
        &[("path", dir_path)],
        Some("/overrides"),
    );

    Ok(())
}

/// List all overrides.
pub async fn list_overrides(
    runner: &dyn CommandRunner,
    parsing_cfg: &ParsingConfigValues,
    rustup_path: &str,
) -> AppResult<Vec<OverrideInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;
    let output = runner.run(rustup_path, &["override", "list"], 30).await?;
    Ok(parsing::parse_override_list(
        &output,
        &parsing_cfg.no_overrides,
    ))
}

/// Validate that a directory path exists and is actually a directory.
fn validate_dir_path(dir_path: &str) -> AppResult<()> {
    let path = std::path::Path::new(dir_path);
    if !path.exists() {
        return Err(AppError::Command(format!(
            "directory does not exist: {dir_path}"
        )));
    }
    if !path.is_dir() {
        return Err(AppError::Command(format!(
            "path is not a directory: {dir_path}"
        )));
    }
    Ok(())
}
