//! Domain types for system notifications.
//!
//! Defines notification categories, priorities, records, and per-category
//! user preferences.  All types are pure domain models with no I/O or
//! framework dependencies — only `serde` for IPC serialization.

use serde::{Deserialize, Serialize};

// ── Notification categories ──

/// Notification categories for filtering and per-category toggle control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    #[serde(rename = "install")]
    Install,
    #[serde(rename = "update")]
    Update,
    #[serde(rename = "operation")]
    Operation,
}

impl Category {}

/// Notification priority affecting display style and urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    #[serde(rename = "high")]
    High,
    #[serde(rename = "medium")]
    Medium,
    #[serde(rename = "low")]
    Low,
}

// ── Notification records ──

/// A single notification record stored in the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    /// Stable unique ID (auto-increment from DB).
    pub id: u64,
    /// Category for filtering and toggle control.
    pub category: Category,
    /// Priority level.
    pub priority: Priority,
    /// Short title line (legacy — prefer `notif_key` for i18n).
    #[serde(default)]
    pub title: String,
    /// Detailed body text (legacy — prefer `notif_key` for i18n).
    #[serde(default)]
    pub body: String,
    /// vue-i18n key for resolving title/body on the frontend.
    /// When present, the frontend uses `$t()` instead of raw `title`/`body`.
    #[serde(default)]
    pub notif_key: Option<String>,
    /// JSON-serialised interpolation params (e.g. `{"channel":"stable"}`).
    #[serde(default)]
    pub params_json: Option<String>,
    /// Optional frontend route to navigate to on click (e.g. `/about`).
    #[serde(default)]
    pub action_route: Option<String>,
    /// Whether the user has dismissed / read this notification.
    #[serde(default)]
    pub is_read: bool,
    /// Whether the user has enabled notification sounds in settings.
    #[serde(default)]
    pub sound_enabled: bool,
    /// User's default priority preference from settings ("high" / "medium" / "low").
    #[serde(default)]
    pub default_priority: String,
    /// Unix timestamp in milliseconds.
    pub created_at: i64,
}

/// Payload for creating a new notification (id is assigned by the DB).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewNotification {
    pub category: Category,
    pub priority: Priority,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// vue-i18n key for resolving title/body on the frontend.
    #[serde(default)]
    pub notif_key: Option<String>,
    /// JSON-serialised interpolation params.
    #[serde(default)]
    pub params_json: Option<String>,
    #[serde(default)]
    pub action_route: Option<String>,
}

// ── Per-category notification preferences ──

fn default_priority() -> String {
    "medium".to_string()
}

/// Per-category toggles and global notification preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationsConfig {
    /// Master switch — when false, no notifications of any kind are emitted.
    #[serde(default)]
    pub enabled: bool,

    /// Per-category enable/disable flags.
    #[serde(default)]
    pub install_progress: bool,
    #[serde(default)]
    pub system_updates: bool,
    #[serde(default)]
    pub operation_events: bool,

    /// Default priority for auto-generated notifications ("high" / "medium" / "low").
    #[serde(default = "default_priority")]
    pub default_priority: String,

    /// Do-not-disturb mode — notifications are still recorded but not shown as popups.
    #[serde(default)]
    pub do_not_disturb: bool,

    /// Whether desktop notification sounds are enabled.
    #[serde(default)]
    pub sound_enabled: bool,

    /// Auto-cleanup: delete read notifications older than this many minutes (0 = disabled).
    #[serde(default)]
    #[serde(alias = "auto_cleanup_days")]
    pub auto_cleanup_minutes: u32,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            install_progress: false,
            system_updates: false,
            operation_events: false,
            default_priority: default_priority(),
            do_not_disturb: false,
            sound_enabled: false,
            auto_cleanup_minutes: 0,
        }
    }
}

impl NotificationsConfig {
    /// Check whether notifications of a given category should be emitted.
    pub fn is_category_enabled(&self, cat: Category) -> bool {
        if !self.enabled {
            return false;
        }
        match cat {
            Category::Install => self.install_progress,
            Category::Update => self.system_updates,
            Category::Operation => self.operation_events,
        }
    }

    /// Validate all fields.
    pub fn validate(&self) -> Result<(), String> {
        let valid_priorities = ["high", "medium", "low"];
        if !valid_priorities.contains(&self.default_priority.as_str()) {
            return Err(format!(
                "Invalid default_priority '{}'. Must be one of: {}",
                self.default_priority,
                valid_priorities.join(", ")
            ));
        }
        Ok(())
    }
}

// ── i18n notification keys ──

/// Typed notification key — each variant maps to a vue-i18n key path
/// (e.g. `"notifications.messages.toolchain_installed"`).
///
/// Actual localised messages live in the frontend locale files:
/// `src/locales/{lang}/notifications.ts`.  Adding a new language only
/// requires creating a new locale file — no Rust code changes needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum NotificationKey {
    ToolchainInstalled,
    ToolchainUninstalled,
    ToolchainInstallFailed,
    DefaultToolchainChanged,
    RustEnvInstalled,
    RustEnvInstallFailed,
    CrmInstalled,
    PluginInstalled,
    PluginInstallFailed,
    PluginUninstalled,
    PluginUpdated,
    PluginUpdateFailed,
    ToolchainUpdatesAvailable,
    ToolchainsUpdated,
    ToolchainUpdateFailed,
    RustupUpdated,
    RustupUpdateFailed,
    NetworkDiagFailed,
    ReleaseSynced,
    ComponentAdded,
    ComponentRemoved,
    TargetAdded,
    TargetRemoved,
    MirrorSwitched,
    MirrorBest,
    MirrorReset,
    EnvVarSet,
    EnvVarRemoved,
    EnvVarPersisted,
    PersistVarRemoved,
    OverrideSet,
    OverrideRemoved,
    EnvCheckFailed,
}

/// A single param for body template substitution (placeholder → value).
/// The placeholder keys match the i18n interpolation keys in the locale files.
pub type NotifParam<'a> = (&'a str, &'a str);

impl NotificationKey {
    /// Returns the vue-i18n key path for this notification type.
    ///
    /// The frontend resolves messages via:
    ///   `$t(\`notifications.messages.{key}.title\`)` and
    ///   `$t(\`notifications.messages.{key}.body\`, params)`
    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::ToolchainInstalled => "toolchain_installed",
            Self::ToolchainUninstalled => "toolchain_uninstalled",
            Self::ToolchainInstallFailed => "toolchain_install_failed",
            Self::DefaultToolchainChanged => "default_toolchain_changed",
            Self::RustEnvInstalled => "rust_env_installed",
            Self::RustEnvInstallFailed => "rust_env_install_failed",
            Self::CrmInstalled => "crm_installed",
            Self::PluginInstalled => "plugin_installed",
            Self::PluginInstallFailed => "plugin_install_failed",
            Self::PluginUninstalled => "plugin_uninstalled",
            Self::PluginUpdated => "plugin_updated",
            Self::PluginUpdateFailed => "plugin_update_failed",
            Self::ToolchainUpdatesAvailable => "toolchain_updates_available",
            Self::ToolchainsUpdated => "toolchains_updated",
            Self::ToolchainUpdateFailed => "toolchain_update_failed",
            Self::RustupUpdated => "rustup_updated",
            Self::RustupUpdateFailed => "rustup_update_failed",
            Self::NetworkDiagFailed => "network_diag_failed",
            Self::ReleaseSynced => "release_synced",
            Self::ComponentAdded => "component_added",
            Self::ComponentRemoved => "component_removed",
            Self::TargetAdded => "target_added",
            Self::TargetRemoved => "target_removed",
            Self::MirrorSwitched => "mirror_switched",
            Self::MirrorBest => "mirror_best",
            Self::MirrorReset => "mirror_reset",
            Self::EnvVarSet => "env_var_set",
            Self::EnvVarRemoved => "env_var_removed",
            Self::EnvVarPersisted => "env_var_persisted",
            Self::PersistVarRemoved => "persist_var_removed",
            Self::OverrideSet => "override_set",
            Self::OverrideRemoved => "override_removed",
            Self::EnvCheckFailed => "env_check_failed",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_category_enabled_false_when_master_switch_off() {
        let config = NotificationsConfig {
            enabled: false,
            install_progress: true,
            system_updates: true,
            operation_events: true,
            ..Default::default()
        };
        assert!(!config.is_category_enabled(Category::Install));
        assert!(!config.is_category_enabled(Category::Update));
        assert!(!config.is_category_enabled(Category::Operation));
    }

    #[test]
    fn test_is_category_enabled_maps_each_category_to_its_flag() {
        let config = NotificationsConfig {
            enabled: true,
            install_progress: true,
            system_updates: false,
            operation_events: false,
            ..Default::default()
        };
        assert!(config.is_category_enabled(Category::Install));
        assert!(!config.is_category_enabled(Category::Update));
        assert!(!config.is_category_enabled(Category::Operation));

        let config = NotificationsConfig {
            enabled: true,
            install_progress: false,
            system_updates: false,
            operation_events: true,
            ..Default::default()
        };
        assert!(!config.is_category_enabled(Category::Install));
        assert!(!config.is_category_enabled(Category::Update));
        assert!(config.is_category_enabled(Category::Operation));
    }

    #[test]
    fn test_notifications_config_validate_accepts_valid_priorities() {
        for priority in ["high", "medium", "low"] {
            let config = NotificationsConfig {
                default_priority: priority.to_string(),
                ..Default::default()
            };
            assert!(config.validate().is_ok());
        }
    }

    #[test]
    fn test_notifications_config_validate_rejects_invalid_priority() {
        let config = NotificationsConfig {
            default_priority: "urgent".to_string(),
            ..Default::default()
        };
        let err = config.validate().unwrap_err();
        assert!(err.contains("'urgent'"));
        assert!(err.contains("Must be one of: high, medium, low"));
    }

    #[test]
    fn test_notifications_config_serde_applies_defaults() {
        let config: NotificationsConfig = serde_json::from_str("{}").unwrap();
        assert!(!config.enabled);
        assert!(!config.install_progress);
        assert!(!config.system_updates);
        assert!(!config.operation_events);
        assert_eq!(config.default_priority, "medium");
        assert_eq!(config.auto_cleanup_minutes, 0);
    }

    #[test]
    fn test_notifications_config_serde_auto_cleanup_days_alias() {
        let config: NotificationsConfig =
            serde_json::from_str(r#"{"auto_cleanup_days": 30}"#).unwrap();
        assert_eq!(config.auto_cleanup_minutes, 30);
    }

    #[test]
    fn test_category_serde_uses_renamed_lowercase_values() {
        assert_eq!(
            serde_json::to_string(&Category::Install).unwrap(),
            "\"install\""
        );
        assert_eq!(
            serde_json::to_string(&Category::Update).unwrap(),
            "\"update\""
        );
        assert_eq!(
            serde_json::to_string(&Category::Operation).unwrap(),
            "\"operation\""
        );
        let parsed: Category = serde_json::from_str("\"update\"").unwrap();
        assert_eq!(parsed, Category::Update);
    }

    #[test]
    fn test_priority_serde_uses_renamed_lowercase_values() {
        assert_eq!(serde_json::to_string(&Priority::High).unwrap(), "\"high\"");
        assert_eq!(
            serde_json::to_string(&Priority::Medium).unwrap(),
            "\"medium\""
        );
        assert_eq!(serde_json::to_string(&Priority::Low).unwrap(), "\"low\"");
        let parsed: Priority = serde_json::from_str("\"low\"").unwrap();
        assert_eq!(parsed, Priority::Low);
    }

    #[test]
    fn test_notification_key_i18n_key_mappings() {
        assert_eq!(
            NotificationKey::ToolchainInstalled.i18n_key(),
            "toolchain_installed"
        );
        assert_eq!(
            NotificationKey::MirrorSwitched.i18n_key(),
            "mirror_switched"
        );
        assert_eq!(
            NotificationKey::EnvCheckFailed.i18n_key(),
            "env_check_failed"
        );
    }

    #[test]
    fn test_new_notification_serde_defaults_optional_fields() {
        let json = r#"{"category":"install","priority":"high"}"#;
        let notif: NewNotification = serde_json::from_str(json).unwrap();
        assert_eq!(notif.category, Category::Install);
        assert_eq!(notif.priority, Priority::High);
        assert_eq!(notif.title, "");
        assert_eq!(notif.body, "");
        assert!(notif.notif_key.is_none());
        assert!(notif.params_json.is_none());
        assert!(notif.action_route.is_none());
    }
}
