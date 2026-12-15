//! Environment variable business logic.
//!
//! Builds metadata lists from the database and handles special env var actions
//! (e.g., RUST_LOG level synchronization).

use crate::domain::error::{AppError, AppResult};
use crate::domain::logging;
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::repository::EnvVarRepository;
use crate::domain::toolchain::entity::EnvVarMeta;

/// Validate an environment variable name before it is set.
pub fn validate_env_var_name(name: &str) -> AppResult<()> {
    if name.is_empty() {
        return Err(AppError::Config(
            "Variable name cannot be empty".to_string(),
        ));
    }
    if name.contains('=') || name.contains('\0') {
        return Err(AppError::Config(
            "Variable name contains invalid characters".to_string(),
        ));
    }
    Ok(())
}

/// Update environment variable metadata in the database.
///
/// If `old_category` is provided and differs from `category`, the old entry
/// is deleted first (handles category change / rename).
#[allow(clippy::too_many_arguments)]
pub fn update_env_var_meta(
    repo: &dyn EnvVarRepository,
    category: String,
    name: String,
    description: String,
    rec: Option<String>,
    def: Option<String>,
    notes: String,
    old_category: Option<String>,
    old_name: Option<String>,
) -> AppResult<()> {
    if name.is_empty() {
        return Err(AppError::Config(
            "Variable name cannot be empty".to_string(),
        ));
    }

    let entry = crate::domain::toolchain::entity::EnvVarEntryConfig {
        rec,
        def,
        description,
        notes,
    };

    // If category or name changed, delete the old entry first
    if let Some(old_cat) = old_category {
        let old_n = old_name.as_deref().unwrap_or(&name);
        if old_cat != category || old_n != name {
            let _ = repo.delete_env_var_meta(&old_cat, old_n);
        }
    }

    repo.set_env_var_meta(&category, &name, &entry)
        .map_err(|e| AppError::Config(format!("failed to update env var meta: {e}")))?;

    Ok(())
}

/// Build EnvVarMeta list from the store.
///
/// Returns entries in a deterministic order: categories follow the
/// canonical order (rustup → cargo → rustc), and variables within each
/// category are sorted alphabetically by name.
pub fn build_env_var_metas_from_db(repo: &dyn EnvVarRepository) -> Vec<EnvVarMeta> {
    let env_vars = repo.get_env_var_metas();
    let mut metas = Vec::new();

    // Fixed category order for stable output
    let category_order: [&str; 5] = [
        "paths_cache",
        "network_proxy",
        "build_perf",
        "debug_diag",
        "misc",
    ];

    // First, emit categories in the fixed order
    for cat in &category_order {
        if let Some(vars) = env_vars.get(*cat) {
            let mut sorted: Vec<_> = vars.iter().collect();
            sorted.sort_by_key(|(name, _)| *name);
            for (name, entry) in sorted {
                metas.push(EnvVarMeta {
                    name: name.clone(),
                    category: cat.to_string(),
                    description: entry.description.clone(),
                    rec: entry.rec.clone(),
                    def: entry.def.clone(),
                    notes: entry.notes.clone(),
                });
            }
        }
    }

    // Then, emit any extra categories not in the canonical list (sorted)
    let mut extra_cats: Vec<_> = env_vars
        .keys()
        .filter(|c| !category_order.contains(&c.as_str()))
        .collect();
    extra_cats.sort();
    for cat in extra_cats {
        if let Some(vars) = env_vars.get(cat.as_str()) {
            let mut sorted: Vec<_> = vars.iter().collect();
            sorted.sort_by_key(|(name, _)| *name);
            for (name, entry) in sorted {
                metas.push(EnvVarMeta {
                    name: name.clone(),
                    category: cat.clone(),
                    description: entry.description.clone(),
                    rec: entry.rec.clone(),
                    def: entry.def.clone(),
                    notes: entry.notes.clone(),
                });
            }
        }
    }

    metas
}

/// Handle special environment variable actions when setting.
pub fn handle_special_env_var_set(
    notifier: &dyn crate::domain::ports::Notifier,
    name: &str,
    value: &str,
) {
    if name.to_uppercase().as_str() == "RUST_LOG" {
        if let Some(log_level) = logging::LogLevel::parse(value) {
            let old_level = logging::get_min_log_level_str();
            logging::set_min_log_level(log_level);
            logging::logger().info(
                "env",
                &format!("RUST_LOG changed from {} to {}", old_level, value),
            );
        } else {
            logging::logger().warn(
                "env",
                &format!("Invalid RUST_LOG value: '{}', using default", value),
            );
        }
    }

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::EnvVarSet,
        &[("name", name), ("value", value)],
        Some("/env-vars"),
    );
}

/// Handle special environment variable actions when removing.
pub fn handle_special_env_var_remove(notifier: &dyn crate::domain::ports::Notifier, name: &str) {
    if name.to_uppercase().as_str() == "RUST_LOG" {
        let old_level = logging::get_min_log_level_str();
        logging::set_min_log_level(logging::LogLevel::Error);
        logging::logger().info(
            "env",
            &format!(
                "RUST_LOG removed, log level reset from {} to ERROR",
                old_level
            ),
        );
    }

    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::EnvVarRemoved,
        &[("name", name)],
        Some("/env-vars"),
    );
}
