//! Locale management commands — thin forwarding layer.
//!
//! These commands delegate all business logic to `application::locale`.

use crate::application::locale as locale_svc;
use crate::domain::error::AppResult;
use tauri::Manager;

// Re-export for backward compatibility
#[allow(unused_imports)]
pub use crate::application::locale::{LocaleInfo, LocaleScanState, is_valid_locale_code};

/// Tauri command: Get the list of available locales.
/// Results are cached for 5 minutes unless force_refresh is true.
#[tauri::command]
pub fn list_available_locales(
    app: tauri::AppHandle,
    state: tauri::State<'_, LocaleScanState>,
    force_refresh: Option<bool>,
) -> Vec<LocaleInfo> {
    let app_state = app.try_state::<crate::state::AppState>();
    let store = app_state
        .as_ref()
        .map(|s| &*s.store as &dyn crate::domain::repository::ConfigRepository);
    let resource_dir = app.path().resource_dir().ok();
    locale_svc::get_locales_from_config_or_db(
        store,
        resource_dir.as_deref(),
        &state,
        force_refresh.unwrap_or(false),
    )
}

/// Get the current persisted locale.
#[tauri::command]
pub fn get_locale() -> String {
    let config = locale_svc::load_locale_config(
        crate::infrastructure::app_paths::app_paths().locale_config_path(),
    );
    config.current_locale
}

/// Set and persist the locale preference.
/// Also updates `AppState.locale` so that `notifier::notify()` renders
/// notification messages in the correct language.
#[tauri::command]
pub fn set_locale(
    app: tauri::AppHandle,
    scan_state: tauri::State<'_, LocaleScanState>,
    app_state: tauri::State<'_, crate::state::AppState>,
    locale: String,
) -> AppResult<()> {
    let store = Some(&*app_state.store as &dyn crate::domain::repository::ConfigRepository);
    let resource_dir = app.path().resource_dir().ok();
    locale_svc::set_locale(
        store,
        resource_dir.as_deref(),
        &scan_state,
        &app_state.locale,
        crate::infrastructure::app_paths::app_paths().locale_config_path(),
        locale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_locale_codes() {
        assert!(is_valid_locale_code("en"));
        assert!(is_valid_locale_code("zh-CN"));
        assert!(is_valid_locale_code("pt-BR"));
        assert!(is_valid_locale_code("fr-CA"));
        assert!(is_valid_locale_code("ja"));
        assert!(is_valid_locale_code("ko"));
    }

    #[test]
    fn test_invalid_locale_codes() {
        assert!(!is_valid_locale_code(""));
        assert!(!is_valid_locale_code("EN"));
        assert!(!is_valid_locale_code("zh-cn"));
        assert!(!is_valid_locale_code("a"));
        assert!(!is_valid_locale_code("abcd"));
        assert!(!is_valid_locale_code("zh-CN-extra"));
        assert!(!is_valid_locale_code("12-34"));
        assert!(!is_valid_locale_code(".hidden"));
        assert!(!is_valid_locale_code("node_modules"));
    }
}
