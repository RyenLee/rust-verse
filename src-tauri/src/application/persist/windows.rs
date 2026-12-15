//! Windows implementation using winreg + WM_SETTINGCHANGE.

use super::broadcast_env_change;
use crate::domain::error::{AppError, AppResult};

#[cfg(windows)]
pub(super) fn persist_env_var_windows(name: &str, value: &str) -> AppResult<()> {
    use winreg::RegKey;
    use winreg::enums::*;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu
        .open_subkey_with_flags("Environment", KEY_READ | KEY_SET_VALUE)
        .map_err(|e| AppError::Config(format!("failed to open registry: {e}")))?;

    env.set_value(name, &value)
        .map_err(|e| AppError::Config(format!("failed to set registry value: {e}")))?;

    if name == "CARGO_HOME" {
        let _ = add_cargo_home_bin_to_path_windows(&env, value);
    }

    broadcast_env_change();
    Ok(())
}

#[cfg(windows)]
fn add_cargo_home_bin_to_path_windows(
    env: &winreg::RegKey,
    cargo_home_value: &str,
) -> AppResult<()> {
    let resolved_bin = format!(r"{}\bin", cargo_home_value);
    let current_path: Result<String, _> = env.get_value("Path");
    let new_path = match current_path {
        Ok(path) => {
            let entries: Vec<&str> = path.split(';').collect();
            let legacy_entry = format!("%{}%\\bin", "CARGO_HOME");
            if entries
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&resolved_bin))
            {
                return Ok(());
            }
            if entries
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&legacy_entry))
            {
                return Ok(());
            }
            if path.ends_with(';') {
                format!("{}{}", path, resolved_bin)
            } else {
                format!("{};{}", path, resolved_bin)
            }
        }
        Err(_) => resolved_bin.clone(),
    };
    env.set_value("Path", &new_path)
        .map_err(|e| AppError::Config(format!("failed to update PATH in registry: {e}")))?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn remove_persisted_env_var_windows(name: &str) -> AppResult<()> {
    use winreg::RegKey;
    use winreg::enums::*;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu
        .open_subkey_with_flags("Environment", KEY_READ | KEY_SET_VALUE)
        .map_err(|e| AppError::Config(format!("failed to open registry: {e}")))?;

    if env.get_raw_value(name).is_err() {
        return Ok(());
    }
    if name == "CARGO_HOME" {
        let cargo_home_value: Result<String, _> = env.get_value("CARGO_HOME");
        let _ = remove_cargo_home_bin_from_path_windows(&env, cargo_home_value.ok());
    }
    env.delete_value(name)
        .map_err(|e| AppError::Config(format!("failed to delete registry value: {e}")))?;
    broadcast_env_change();
    Ok(())
}

#[cfg(windows)]
fn remove_cargo_home_bin_from_path_windows(
    env: &winreg::RegKey,
    cargo_home_value: Option<String>,
) -> AppResult<()> {
    let legacy_entry = r"%CARGO_HOME%\bin";
    let current_path: Result<String, _> = env.get_value("Path");
    if let Ok(path) = current_path {
        let entries: Vec<&str> = path.split(';').collect();
        let filtered: Vec<&str> = entries
            .iter()
            .filter(|e| {
                if e.eq_ignore_ascii_case(legacy_entry) {
                    return false;
                }
                if let Some(ref val) = cargo_home_value {
                    let resolved = format!(r"{}\bin", val);
                    if e.eq_ignore_ascii_case(&resolved) {
                        return false;
                    }
                }
                true
            })
            .copied()
            .collect();
        if filtered.len() != entries.len() {
            let new_path = filtered.join(";");
            env.set_value("Path", &new_path)
                .map_err(|e| AppError::Config(format!("failed to update PATH in registry: {e}")))?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn is_env_var_persisted_windows(name: &str) -> AppResult<bool> {
    use winreg::RegKey;
    use winreg::enums::*;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu
        .open_subkey_with_flags("Environment", KEY_READ)
        .map_err(|e| AppError::Config(format!("failed to open registry: {e}")))?;
    Ok(env.get_raw_value(name).is_ok())
}

#[cfg(windows)]
fn known_rust_env_var_names() -> Vec<String> {
    vec![
        "CARGO_HOME".to_string(),
        "RUSTUP_HOME".to_string(),
        "CARGO_BUILD_TARGET_DIR".to_string(),
        "CARGO_TARGET_DIR".to_string(),
        "CARGO_INCREMENTAL".to_string(),
        "CARGO_NET_GIT_FETCH_WITH_CLI".to_string(),
        "CARGO_NET_RETRY".to_string(),
        "CARGO_TERM_COLOR".to_string(),
        "CARGO_HTTP_TIMEOUT".to_string(),
        "HTTP_PROXY".to_string(),
        "HTTPS_PROXY".to_string(),
        "NO_PROXY".to_string(),
        "RUSTUP_DIST_SERVER".to_string(),
        "RUSTUP_UPDATE_ROOT".to_string(),
        "RUSTFLAGS".to_string(),
        "CARGO_MAKEFLAGS".to_string(),
        "MIRIFLAGS".to_string(),
        "RUST_BACKTRACE".to_string(),
        "RUST_LOG".to_string(),
        "RUSTC_BOOTSTRAP".to_string(),
        "CARGO_PROFILE_RELEASE_LTO".to_string(),
        "CARGO_PROFILE_RELEASE_CODEGEN_UNITS".to_string(),
        "CARGO_PROFILE_DEV_OPT_LEVEL".to_string(),
        "RUSTC_FORCE_INCREMENTAL".to_string(),
    ]
}

#[cfg(windows)]
pub(super) fn list_persisted_env_vars_windows() -> AppResult<Vec<String>> {
    use winreg::RegKey;
    use winreg::enums::*;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu
        .open_subkey_with_flags("Environment", KEY_READ)
        .map_err(|e| AppError::Config(format!("failed to open registry: {e}")))?;

    let known = known_rust_env_var_names();
    let mut result = Vec::new();
    for name in &known {
        if env.get_raw_value(name).is_ok() {
            result.push(name.clone());
        }
    }
    let rust_prefixes = ["RUST", "CARGO", "MIRIFLAGS"];
    for (name, _) in env.enum_values().filter_map(|r| r.ok()) {
        if !result.contains(&name) && rust_prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            result.push(name);
        }
    }
    Ok(result)
}
