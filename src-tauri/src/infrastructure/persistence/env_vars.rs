//! Environment variable metadata entries storage.

use std::collections::HashMap;

use redb::{Database, ReadableDatabase, ReadableTable};

use super::tables::ENV_VARS;
use crate::domain::toolchain::entity::EnvVarEntryConfig;
use crate::infrastructure::config::defaults;

// ---------------------------------------------------------------------------
// Env vars CRUD
// ---------------------------------------------------------------------------

/// Get all environment variable entries, grouped by category.
pub fn get_env_vars(db: &Database) -> HashMap<String, HashMap<String, EnvVarEntryConfig>> {
    let mut result: HashMap<String, HashMap<String, EnvVarEntryConfig>> = HashMap::new();
    let Ok(read_tx) = db.begin_read() else {
        return defaults::env_vars();
    };
    let Ok(table) = read_tx.open_table(ENV_VARS) else {
        return defaults::env_vars();
    };

    for entry in table.range(..).ok().into_iter().flatten() {
        let Ok(pair) = entry else { continue };
        let key = pair.0.value();
        let Ok(entry_config) = serde_json::from_slice::<EnvVarEntryConfig>(pair.1.value()) else {
            continue;
        };
        // Key format: "category::VAR_NAME"
        let (category, var_name) = key.split_once("::").unwrap_or(("", key));
        result
            .entry(category.to_string())
            .or_default()
            .insert(var_name.to_string(), entry_config);
    }

    if result.is_empty() {
        return defaults::env_vars();
    }
    result
}

/// Get env var entries for a specific category.
#[allow(dead_code)]
pub fn get_env_vars_by_category(
    db: &Database,
    category: &str,
) -> HashMap<String, EnvVarEntryConfig> {
    let mut all = get_env_vars(db);
    all.remove(category).unwrap_or_default()
}

/// Set a single env var entry.
#[allow(dead_code)]
pub fn set_env_var_entry(
    db: &Database,
    category: &str,
    var_name: &str,
    entry: &EnvVarEntryConfig,
) -> Result<(), redb::Error> {
    let key = format!("{category}::{var_name}");
    // B1例外: EnvVarEntryConfig 为固定结构体（String/u16 等），serde_json 序列化理论不可失败；
    // 函数错误类型为 redb::Error 无法表达序列化错误，静默 unwrap_or_default 会写入坏数据。
    let data = serde_json::to_vec(entry).expect("serializing env var entry should not fail");
    let write_tx = db.begin_write()?;
    {
        let mut table = write_tx.open_table(ENV_VARS)?;
        table.insert(key.as_str(), data.as_slice())?;
    }
    write_tx.commit()?;
    Ok(())
}

/// Delete a single env var entry.
#[allow(dead_code)]
pub fn delete_env_var_entry(
    db: &Database,
    category: &str,
    var_name: &str,
) -> Result<bool, redb::Error> {
    let key = format!("{category}::{var_name}");
    let write_tx = db.begin_write()?;
    let removed = {
        let mut table = write_tx.open_table(ENV_VARS)?;
        table.remove(key.as_str())?.is_some()
    };
    write_tx.commit()?;
    Ok(removed)
}
