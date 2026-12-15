//! RedbDataStore — concrete redb-backed implementation of all repository traits.

use std::sync::Arc;

use crate::domain::repository::{
    ConfigRepository, DataStore, EnvVarRepository, PluginRepository, RepositoryError,
    SettingsRepository,
};
use crate::domain::toolchain::entity::EnvVarEntryConfig;

use super::config::{get_settings_json, set_settings_json};
use super::env_vars::{delete_env_var_entry, get_env_vars, set_env_var_entry};
use super::simple::{
    get_plugin_names, get_simple, get_simple_batch, set_plugin_names, set_simple, set_simple_batch,
};

// ---------------------------------------------------------------------------
// RedbDataStore — implements domain repository traits on top of redb
// ---------------------------------------------------------------------------

/// Concrete redb-backed implementation of all repository traits.
///
/// Created once in `lib.rs` and shared via `Arc<dyn DataStore>` throughout the application.
#[derive(Clone)]
pub struct RedbDataStore {
    pub(crate) db: Arc<redb::Database>,
}

impl RedbDataStore {
    pub fn new(db: Arc<redb::Database>) -> Self {
        Self { db }
    }

    #[allow(dead_code)]
    pub fn inner_db(&self) -> Arc<redb::Database> {
        Arc::clone(&self.db)
    }
}

impl ConfigRepository for RedbDataStore {
    fn get_config(&self, key: &str) -> Option<String> {
        get_simple(&self.db, key)
    }

    fn set_config(&self, key: &str, value: &str) -> Result<(), RepositoryError> {
        set_simple(&self.db, key, value).map_err(|e| RepositoryError::Database(e.to_string()))
    }

    fn get_config_batch(&self, keys: &[&str]) -> std::collections::HashMap<String, String> {
        get_simple_batch(&self.db, keys)
    }

    fn set_config_batch(&self, entries: &[(&str, &str)]) -> Result<(), RepositoryError> {
        set_simple_batch(&self.db, entries).map_err(|e| RepositoryError::Database(e.to_string()))
    }
}

impl EnvVarRepository for RedbDataStore {
    fn get_env_var_metas(
        &self,
    ) -> std::collections::HashMap<String, std::collections::HashMap<String, EnvVarEntryConfig>>
    {
        get_env_vars(&self.db)
    }

    fn set_env_var_meta(
        &self,
        category: &str,
        name: &str,
        entry: &EnvVarEntryConfig,
    ) -> Result<(), RepositoryError> {
        set_env_var_entry(&self.db, category, name, entry)
            .map_err(|e| RepositoryError::Database(e.to_string()))
    }

    fn delete_env_var_meta(&self, category: &str, name: &str) -> Result<bool, RepositoryError> {
        delete_env_var_entry(&self.db, category, name)
            .map_err(|e| RepositoryError::Database(e.to_string()))
    }
}

impl PluginRepository for RedbDataStore {
    fn get_plugin_names(&self) -> Vec<String> {
        get_plugin_names(&self.db)
    }

    fn set_plugin_names(&self, names: &[String]) -> Result<(), RepositoryError> {
        set_plugin_names(&self.db, names).map_err(|e| RepositoryError::Database(e.to_string()))
    }
}

impl SettingsRepository for RedbDataStore {
    fn get_settings(&self) -> Option<String> {
        get_settings_json(&self.db)
    }

    fn set_settings(&self, json: &str) -> Result<(), RepositoryError> {
        set_settings_json(&self.db, json).map_err(|e| RepositoryError::Database(e.to_string()))
    }
}

impl DataStore for RedbDataStore {}
