use crate::application::services::system as system_svc;
use crate::domain::error::{AppError, AppResult};
use crate::domain::toolchain::constants::{event_name, log_module, system_binary};
use crate::domain::toolchain::entity::TerminalReinitResult;
use crate::infrastructure::system::env::binary_exists;
use crate::infrastructure::{installer, logger};
use crate::state::AppState;
use tauri::Emitter;

/// Internal logic for refreshing process PATH and Rust-related env vars.
pub fn refresh_process_path_inner() -> AppResult<String> {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut added: Vec<String> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use crate::domain::toolchain::constants::{rustup_mirror_var, system_env};
        use crate::infrastructure::system::env::{read_system_env_var, read_user_env_var};

        let mut new_path_parts: Vec<String> = Vec::new();
        if let Some(system_path) = read_system_env_var(system_env::PATH) {
            new_path_parts.push(system_path);
        }
        if let Some(user_path) = read_user_env_var(system_env::PATH) {
            new_path_parts.push(user_path);
        }

        if !new_path_parts.is_empty() {
            let new_path = new_path_parts.join(";");
            let old_path = std::env::var(system_env::PATH).unwrap_or_default();
            if new_path != old_path {
                unsafe {
                    std::env::set_var(system_env::PATH, &new_path);
                }
                added.push(format!("PATH updated ({} chars)", new_path.len()));
            }
        }

        for var_name in &[
            system_env::CARGO_HOME,
            system_env::RUSTUP_HOME,
            rustup_mirror_var::RUSTUP_DIST_SERVER,
            rustup_mirror_var::RUSTUP_UPDATE_ROOT,
        ] {
            let current = std::env::var(var_name).ok();
            let from_system = read_system_env_var(var_name);
            let from_user = read_user_env_var(var_name);
            let registry_val = from_user.or(from_system);
            if current != registry_val
                && let Some(val) = &registry_val
            {
                unsafe {
                    std::env::set_var(var_name, val);
                }
                added.push(format!("{var_name}={val}"));
            }
        }
    }

    if added.is_empty() {
        Ok("No changes detected.".to_string())
    } else {
        Ok(format!("Updated: {}", added.join(", ")))
    }
}

/// Refresh the current process PATH from the Windows Registry.
#[tauri::command]
pub fn refresh_process_path() -> AppResult<String> {
    refresh_process_path_inner()
}

/// Check whether a binary is functionally available by running `<name> --version`.
/// Returns `true` only if the command executes successfully.
async fn is_binary_functional(name: &str) -> bool {
    let mut cmd = tokio::process::Command::new(name);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    tokio::time::timeout(std::time::Duration::from_secs(5), cmd.output())
        .await
        .map(|result| result.map(|o| o.status.success()).unwrap_or(false))
        .unwrap_or(false)
}

/// Uninstall rustup via `rustup self uninstall`.
#[tauri::command]
pub async fn uninstall_rustup(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> AppResult<String> {
    let rustup = state
        .store
        .get_config("binaries.rustup")
        .unwrap_or_else(|| system_binary::RUSTUP.to_string());
    if !binary_exists(&rustup) {
        return Err(crate::domain::error::AppError::Command(
            "rustup is not installed".to_string(),
        ));
    }

    let result = system_svc::uninstall_rustup(&app, &rustup).await;
    if result.is_ok() {
        *state.rustup_path.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *state.cargo_path.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    result
}

#[cfg(target_os = "windows")]
async fn install_rustup_windows(app: tauri::AppHandle) -> AppResult<()> {
    let installer_path = installer::ensure_installer(&app).await?;
    installer::execute_installer(app, &installer_path).await?;
    let _ = refresh_process_path_inner();
    Ok(())
}

#[cfg(not(target_os = "windows"))]
async fn install_rustup_unix(app: tauri::AppHandle) -> AppResult<()> {
    let installer_path = installer::ensure_installer(&app).await?;
    installer::execute_installer(app, &installer_path).await?;
    let _ = refresh_process_path_inner();
    Ok(())
}

/// Install rustup using the official installer with streaming output.
#[tauri::command]
pub async fn install_rustup(app: tauri::AppHandle) -> AppResult<()> {
    let log = logger::logger();
    log.info(log_module::INSTALL, "Install rustup requested");

    let _ = refresh_process_path_inner();

    let rustup_ok = is_binary_functional("rustup").await;
    let cargo_ok = is_binary_functional("cargo").await;

    if rustup_ok && cargo_ok {
        log.info(
            log_module::INSTALL,
            "rustup and cargo are already installed, aborting",
        );
        return Err(crate::domain::error::AppError::Command(
            "rustup and cargo are already installed".to_string(),
        ));
    }

    log.info(log_module::INSTALL, "Starting rustup installation...");

    #[cfg(target_os = "windows")]
    {
        let result = install_rustup_windows(app).await;
        match &result {
            Ok(()) => log.info(
                log_module::INSTALL,
                "Rustup installation completed successfully",
            ),
            Err(e) => log.error(
                log_module::INSTALL,
                &format!("Rustup installation failed: {e}"),
            ),
        }
        result
    }

    #[cfg(not(target_os = "windows"))]
    {
        let result = install_rustup_unix(app).await;
        match &result {
            Ok(()) => log.info(
                log_module::INSTALL,
                "Rustup installation completed successfully",
            ),
            Err(e) => log.error(
                log_module::INSTALL,
                &format!("Rustup installation failed: {e}"),
            ),
        }
        result
    }
}

/// Get the log directory path for the frontend.
#[tauri::command]
pub fn get_log_dir() -> String {
    logger::logger().log_dir().to_string_lossy().to_string()
}

/// Write a log message from the frontend to the backend log file.
#[tauri::command]
pub fn frontend_log(level: String, module: String, message: String) {
    logger::logger().log_from_str(&level, &module, &message);
}

/// Request cancellation of the currently running background task.
#[tauri::command]
pub fn cancel_background_task(state: tauri::State<'_, AppState>) -> AppResult<()> {
    state
        .task_state
        .cancel_flag
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.task_state.cancel_notify.notify_one();
    Ok(())
}

/// Check whether a long-running background task is currently executing.
#[tauri::command]
pub fn is_background_task_running(state: tauri::State<'_, AppState>) -> AppResult<bool> {
    let running = *state
        .task_state
        .running
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    Ok(running)
}

/// Invalidate the in-memory config cache so the next read fetches fresh values from the database.
/// Call this after config.toml migration or after any operation that may have modified config values.
#[tauri::command]
pub fn invalidate_config_cache(state: tauri::State<'_, AppState>) -> AppResult<()> {
    state.config_cache.invalidate();
    Ok(())
}

/// Reinitialize the terminal execution environment.
///
/// This should be called after any configuration change that affects subprocess
/// execution: environment variable changes, proxy settings updates, or crate
/// mirror source switching.
///
/// The command performs these steps in order:
/// 1. Cancel any running background task to prevent stale env inheritance
/// 2. Invalidate and refresh the proxy configuration cache
/// 3. Apply proxy environment variables to the current process
/// 4. Refresh PATH and Rust-related environment variables from the system
#[tauri::command]
pub fn reinit_terminal(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    cancel_running_tasks: Option<bool>,
) -> AppResult<TerminalReinitResult> {
    let log = logger::logger();
    log.info(log_module::TERMINAL, "Terminal reinitialization requested");

    let should_cancel = cancel_running_tasks.unwrap_or(true);

    // 1. Cancel running background task only when needed (e.g. proxy/mirror changes)
    let tasks_killed = if should_cancel {
        let running = *state
            .task_state
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if running {
            state
                .task_state
                .cancel_flag
                .store(true, std::sync::atomic::Ordering::SeqCst);
            state.task_state.cancel_notify.notify_one();
            log.info(
                log_module::TERMINAL,
                "Cancelled running background task for reinitialization",
            );
            true
        } else {
            false
        }
    } else {
        false
    };

    // 2. Invalidate proxy cache so next read fetches fresh settings from DB
    crate::infrastructure::proxy::invalidate_cache();

    // 3. Invalidate query cache so rustup list commands re-fetch with new settings
    system_svc::invalidate_query_cache(&*state.query_cache);

    // 4. Invalidate mirror env cache so next subprocess gets fresh registry values
    system_svc::invalidate_mirror_env_cache(&app);

    // 5. Re-read proxy config and apply to current process
    let proxy_config = crate::infrastructure::proxy::get_proxy_config();
    crate::infrastructure::proxy::apply_to_current_process(&proxy_config);
    let proxy_applied = format!("{:?}", proxy_config);
    log.info(
        log_module::TERMINAL,
        &format!("Proxy re-applied: {:?}", proxy_config),
    );

    // 4. Refresh PATH and Rust env vars from system (Windows Registry)
    let env_refreshed = refresh_process_path_inner().unwrap_or_else(|e| format!("Error: {e}"));
    log.info(
        log_module::TERMINAL,
        &format!("Env refreshed: {}", env_refreshed),
    );

    // 5. Broadcast WM_SETTINGCHANGE so Windows-aware processes pick up env changes
    #[cfg(target_os = "windows")]
    {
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
        let env_msg: Vec<u16> = "Environment\0".encode_utf16().collect();
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_msg.as_ptr(),
                SMTO_ABORTIFHUNG,
                5000,
                std::ptr::null_mut(),
            );
        }
        log.info(log_module::TERMINAL, "WM_SETTINGCHANGE broadcast sent");
    }

    let message = if tasks_killed {
        format!(
            "Terminal reinitialized. Background task was cancelled. Proxy: {}. Env: {}",
            proxy_applied, env_refreshed
        )
    } else {
        format!(
            "Terminal reinitialized. Proxy: {}. Env: {}",
            proxy_applied, env_refreshed
        )
    };

    log.info(log_module::TERMINAL, &message);

    Ok(TerminalReinitResult {
        success: true,
        tasks_killed,
        proxy_applied,
        env_refreshed,
        message,
    })
}

/// Resolve the executable that should be launched after an update.
///
/// Linux AppImage 运行时 `current_exe()` 指向临时挂载点内的旧二进制，
/// 更新替换的是 `$APPIMAGE` 指向的 AppImage 文件本身；重启必须优先启动它，
/// 否则会启动旧挂载点（或启动失败），表现为更新后仍是旧版本。
fn resolve_restart_path(
    current_exe: std::path::PathBuf,
    appimage: Option<std::ffi::OsString>,
) -> std::path::PathBuf {
    match appimage {
        Some(path) if !path.is_empty() => std::path::PathBuf::from(path),
        _ => current_exe,
    }
}

fn resolve_restart_executable() -> AppResult<std::path::PathBuf> {
    let current_exe = std::env::current_exe()
        .map_err(|e| AppError::Command(format!("failed to get exe path: {e}")))?;
    Ok(resolve_restart_path(
        current_exe,
        std::env::var_os("APPIMAGE"),
    ))
}

/// Restart the application to apply updates.
/// Spawns a platform-specific restart script, then exits the process.
#[tauri::command]
pub async fn restart_application(app: tauri::AppHandle) -> AppResult<()> {
    let log = logger::logger();
    log.info(log_module::UPDATE, "Application restart requested");

    let exe_path = resolve_restart_executable()?;

    app.emit(event_name::APP_RESTARTING, ()).ok();

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        let script = format!(
            "@echo off\r\n\
             timeout /t 2 /nobreak >nul\r\n\
             start \"\" \"{}\"\r\n\
             del \"%~f0\"\r\n",
            exe_path.display()
        );
        let script_path = std::env::temp_dir().join("rustverse_restart.bat");
        std::fs::write(&script_path, script)
            .map_err(|e| AppError::Command(format!("failed to write restart script: {e}")))?;

        std::process::Command::new("cmd")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| AppError::Command(format!("failed to spawn restart script: {e}")))?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let script = format!("#!/bin/sh\nsleep 1\nexec '{}'\n", exe_path.display());
        let script_path = std::env::temp_dir().join("rustverse_restart.sh");
        std::fs::write(&script_path, script)
            .map_err(|e| AppError::Command(format!("failed to write restart script: {e}")))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).ok();
        }

        std::process::Command::new("sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| AppError::Command(format!("failed to spawn restart script: {e}")))?;
    }

    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    log.info(log_module::UPDATE, "Exiting application for restart");
    app.exit(0);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::resolve_restart_path;
    use std::ffi::OsString;
    use std::path::PathBuf;

    #[test]
    fn restart_prefers_appimage_path_when_present() {
        let current = PathBuf::from("/tmp/.mount_RustVe/usr/bin/rustverse");
        let appimage = OsString::from("/home/user/RustVerse.AppImage");
        assert_eq!(
            resolve_restart_path(current, Some(appimage)),
            PathBuf::from("/home/user/RustVerse.AppImage")
        );
    }

    #[test]
    fn restart_falls_back_to_current_exe() {
        let current = PathBuf::from("/usr/bin/rustverse");
        assert_eq!(resolve_restart_path(current.clone(), None), current);
        assert_eq!(
            resolve_restart_path(current.clone(), Some(OsString::new())),
            current
        );
    }
}
