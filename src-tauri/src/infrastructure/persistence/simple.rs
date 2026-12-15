//! Simple key-value CRUD and official plugin names storage.

use std::collections::HashMap;

use redb::{Database, ReadableDatabase, ReadableTable};

use super::tables::{PLUGINS, SIMPLE};
use crate::infrastructure::config::defaults;

// ---------------------------------------------------------------------------
// Simple key-value CRUD
// ---------------------------------------------------------------------------

/// Read a string value from the `config_simple` table.
pub fn get_simple(db: &Database, key: &str) -> Option<String> {
    let read_tx = db.begin_read().ok()?;
    let table = read_tx.open_table(SIMPLE).ok()?;
    table.get(key).ok()?.map(|v| v.value().to_string())
}

/// Write a string value to the `config_simple` table.
pub fn set_simple(db: &Database, key: &str, value: &str) -> Result<(), redb::Error> {
    let write_tx = db.begin_write()?;
    {
        let mut table = write_tx.open_table(SIMPLE)?;
        table.insert(key, value)?;
    }
    write_tx.commit()?;
    Ok(())
}

/// Read multiple string values from the `config_simple` table in a single transaction.
pub fn get_simple_batch(db: &Database, keys: &[&str]) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let Ok(read_tx) = db.begin_read() else {
        return result;
    };
    let Ok(table) = read_tx.open_table(SIMPLE) else {
        return result;
    };
    for &key in keys {
        if let Ok(Some(guard)) = table.get(key) {
            result.insert(key.to_string(), guard.value().to_string());
        }
    }
    result
}

/// Delete a key from the `config_simple` table.
#[allow(dead_code)]
pub fn delete_simple(db: &Database, key: &str) -> Result<bool, redb::Error> {
    let write_tx = db.begin_write()?;
    let removed = {
        let mut table = write_tx.open_table(SIMPLE)?;
        table.remove(key)?.is_some()
    };
    write_tx.commit()?;
    Ok(removed)
}

/// Write multiple string values to the `config_simple` table in a single transaction.
pub fn set_simple_batch(db: &Database, entries: &[(&str, &str)]) -> Result<(), redb::Error> {
    let write_tx = db.begin_write()?;
    {
        let mut table = write_tx.open_table(SIMPLE)?;
        for (key, value) in entries {
            table.insert(*key, *value)?;
        }
    }
    write_tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Plugin names CRUD
// ---------------------------------------------------------------------------

/// Get the official plugin names list.
pub fn get_plugin_names(db: &Database) -> Vec<String> {
    let Ok(read_tx) = db.begin_read() else {
        return defaults::plugin_names();
    };
    let Ok(table) = read_tx.open_table(PLUGINS) else {
        return defaults::plugin_names();
    };
    let Ok(Some(guard)) = table.get("official") else {
        return defaults::plugin_names();
    };
    serde_json::from_slice(guard.value()).unwrap_or_else(|_| defaults::plugin_names())
}

/// Set the official plugin names list.
#[allow(dead_code)]
pub fn set_plugin_names(db: &Database, names: &[String]) -> Result<(), redb::Error> {
    // B1例外: Vec<String> 为固定结构体，serde_json 序列化理论不可失败；
    // 函数错误类型为 redb::Error 无法表达序列化错误，静默 unwrap_or_default 会写入坏数据。
    let data = serde_json::to_vec(names).expect("serializing plugin names should not fail");
    let write_tx = db.begin_write()?;
    {
        let mut table = write_tx.open_table(PLUGINS)?;
        table.insert("official", data.as_slice())?;
    }
    write_tx.commit()?;
    Ok(())
}
