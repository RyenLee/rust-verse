//! Environment variable persistence business logic.
//!
//! Platform-specific implementations for persisting env vars to the
//! system (Windows Registry or Unix shell config files).

use crate::domain::error::{AppError, AppResult};
use crate::domain::notification::{Category, NotificationKey, Priority};

#[cfg(not(windows))]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(not(windows))]
use unix::{
    is_env_var_persisted_unix, list_persisted_env_vars_unix, persist_env_var_unix,
    remove_persisted_env_var_unix,
};
#[cfg(windows)]
use windows::{
    is_env_var_persisted_windows, list_persisted_env_vars_windows, persist_env_var_windows,
    remove_persisted_env_var_windows,
};

// ============================================================
// Public API — dispatched to platform-specific implementation
// ============================================================

/// Persist an environment variable to the system and notify on success.
pub fn persist_env_var(
    notifier: &dyn crate::domain::ports::Notifier,
    name: &str,
    value: &str,
) -> AppResult<()> {
    persist_env_var_silent(name, value)?;
    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::EnvVarPersisted,
        &[("name", name), ("value", value)],
        Some("/env-vars"),
    );
    Ok(())
}

/// Persist an environment variable without raising a notification.
///
/// Used as a best-effort side effect of `set_env_var`, which raises its own
/// `EnvVarSet` notification.
#[allow(unused_variables)]
pub fn persist_env_var_silent(name: &str, value: &str) -> AppResult<()> {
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

    #[cfg(windows)]
    {
        persist_env_var_windows(name, value)
    }

    #[cfg(not(windows))]
    {
        persist_env_var_unix(name, value)
    }
}

/// Remove a persisted environment variable from the system and notify on success.
pub fn remove_persisted_env_var(
    notifier: &dyn crate::domain::ports::Notifier,
    name: &str,
) -> AppResult<()> {
    remove_persisted_env_var_silent(name)?;
    notifier.notify(
        Category::Operation,
        Priority::Low,
        NotificationKey::PersistVarRemoved,
        &[("name", name)],
        Some("/env-vars"),
    );
    Ok(())
}

/// Remove a persisted environment variable without raising a notification.
///
/// Used as a best-effort side effect of `remove_env_var`, which raises its own
/// `EnvVarRemoved` notification.
#[allow(unused_variables)]
pub fn remove_persisted_env_var_silent(name: &str) -> AppResult<()> {
    if name.is_empty() {
        return Err(AppError::Config(
            "Variable name cannot be empty".to_string(),
        ));
    }

    #[cfg(windows)]
    {
        remove_persisted_env_var_windows(name)
    }

    #[cfg(not(windows))]
    {
        remove_persisted_env_var_unix(name)
    }
}

#[allow(unused_variables)]
pub fn is_env_var_persisted(name: &str) -> AppResult<bool> {
    #[cfg(windows)]
    {
        is_env_var_persisted_windows(name)
    }

    #[cfg(not(windows))]
    {
        is_env_var_persisted_unix(name)
    }
}

pub fn list_persisted_env_vars() -> AppResult<Vec<String>> {
    #[cfg(windows)]
    {
        list_persisted_env_vars_windows()
    }

    #[cfg(not(windows))]
    {
        list_persisted_env_vars_unix()
    }
}

// ============================================================
// Windows implementation using winreg + WM_SETTINGCHANGE
// ============================================================

#[cfg(windows)]
fn broadcast_env_change() {
    unsafe extern "system" {
        fn SendMessageTimeoutW(
            h_wnd: isize,
            msg: u32,
            w_param: usize,
            l_param: *const u16,
            fu_flags: u32,
            u_timeout: u32,
            result: *mut usize,
        ) -> isize;
    }

    const HWND_BROADCAST: isize = 0xffff;
    const WM_SETTINGCHANGE: u32 = 0x001a;
    const SMTO_ABORTIFHUNG: u32 = 0x0002;

    let wide_str: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut _result: usize = 0;
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide_str.as_ptr(),
            SMTO_ABORTIFHUNG,
            5000,
            &mut _result,
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn test_registry_delete_roundtrip() {
        use winreg::RegKey;
        use winreg::enums::*;

        let test_name = "RustVerseDeleteTest";
        let test_value = "test_value_12345";

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let env = hkcu
            .open_subkey_with_flags("Environment", KEY_READ | KEY_SET_VALUE)
            .unwrap();

        env.set_value(test_name, &test_value).unwrap();
        let read_value: String = env.get_value(test_name).unwrap();
        assert_eq!(read_value, test_value);
        env.delete_value(test_name).unwrap();
        let result: Result<String, _> = env.get_value(test_name);
        assert!(result.is_err());

        let _ = env.delete_value(test_name);
    }

    #[cfg(windows)]
    #[test]
    fn test_remove_persisted_env_var_windows() {
        let test_name = "RustVerseRemoveTest";
        let test_value = "test_remove_value";

        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let env = hkcu
            .open_subkey_with_flags(
                "Environment",
                winreg::enums::KEY_READ | winreg::enums::KEY_SET_VALUE,
            )
            .unwrap();

        env.set_value(test_name, &test_value).unwrap();
        let val: String = env.get_value(test_name).unwrap();
        assert_eq!(val, test_value);

        let result = remove_persisted_env_var_windows(test_name);
        assert!(result.is_ok());

        let env_read = hkcu
            .open_subkey_with_flags("Environment", winreg::enums::KEY_READ)
            .unwrap();
        let check: Result<String, _> = env_read.get_value(test_name);
        assert!(check.is_err());

        let _ = env.delete_value(test_name);
    }
}
