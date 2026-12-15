//! User settings use cases.

use crate::domain::base::time::chrono_now_ms;
use crate::domain::repository::DataStore;
use crate::domain::settings::UserSettings;

/// Save user settings to the store.
/// Also triggers notification auto-cleanup if the auto_cleanup_minutes setting is active.
pub fn save_settings(store: &dyn DataStore, settings: &UserSettings) -> Result<(), String> {
    settings.validate()?;
    let json = serde_json::to_string(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    store
        .set_settings(&json)
        .map_err(|e| format!("Failed to save settings: {e}"))?;

    // Trigger auto-cleanup for notifications if the setting is active
    let minutes = settings.notifications.auto_cleanup_minutes;
    if minutes > 0 {
        let cutoff_ms = chrono_now_ms() - (minutes as i64) * 60 * 1000;
        // Fire-and-forget — don't block on cleanup
        let _ = store.notification_delete_read_before(cutoff_ms);
    }

    Ok(())
}
