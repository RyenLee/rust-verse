mod application;
pub mod domain;
pub mod infrastructure;
mod interfaces;
mod startup;
mod state;

use crate::domain::toolchain::constants::{app as app_const, log_module};
use crate::infrastructure::app_paths;
use crate::infrastructure::db::{ensure_version_in_db, open_or_create};
use crate::infrastructure::logger;
use interfaces::commands::component::{add_component, list_components, remove_component};
use interfaces::commands::env_check::{check_env, get_versions};
use interfaces::commands::env_var::{
    delete_env_var_meta, get_env_var, list_env_vars, remove_env_var, set_env_var,
    update_env_var_meta,
};
use interfaces::commands::histver::{
    count_hist_releases, list_hist_releases, search_hist_releases,
};
use interfaces::commands::locale::{
    LocaleScanState, get_locale, list_available_locales, set_locale,
};
use interfaces::commands::manifest::{download_manifests, sync_from_manifests};
use interfaces::commands::mirror::{
    check_crm_installed, crm_best, crm_current, crm_default, crm_list, crm_test, crm_use,
    crm_version, install_crm,
};
use interfaces::commands::notification::{
    notification_delete_read_before, notify_count, notify_create, notify_delete, notify_delete_all,
    notify_list, notify_mark_read, notify_mark_unread, notify_unread_count,
};
use interfaces::commands::override_cmd::{
    get_override, list_overrides, remove_override, set_override,
};
use interfaces::commands::persist::{
    is_env_var_persisted, list_persisted_env_vars, persist_env_var, remove_persisted_env_var,
};
use interfaces::commands::plugin::{
    check_plugin_updates, install_plugin, list_cargo_plugins, search_plugins, uninstall_plugin,
    update_plugin,
};
use interfaces::commands::rustup_mirror::{
    add_rustup_mirror_source, delete_rustup_mirror_source, list_rustup_mirror_sources,
    update_rustup_mirror_source,
};
use interfaces::commands::settings::{get_config, get_settings, save_settings};
use interfaces::commands::system::{
    cancel_background_task, frontend_log, get_log_dir, install_rustup, invalidate_config_cache,
    is_background_task_running, refresh_process_path, reinit_terminal, restart_application,
    uninstall_rustup,
};
use interfaces::commands::target::{add_target, list_targets, remove_target};
use interfaces::commands::toolchain::{
    install_toolchain, list_toolchains, set_default_toolchain, uninstall_toolchain,
};
use interfaces::commands::update::{check_update, diag_network, update_all, update_rustup};
use state::AppState;
use tauri::Manager;

macro_rules! dual_log {
    ($log:expr, $level:expr, $module:expr, $fmt:expr $(, $arg:expr)* $(,)?) => {{
        let msg = format!($fmt $(, $arg)*);
        $log.info($module, &msg);
    }};
    ($log:expr, $level:expr, $module:expr, $fmt:expr) => {{
        $log.info($module, $fmt);
    }};
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = app_paths::init_global();

    let log = logger::logger();
    // Register the file logger as the domain logging port implementation.
    crate::domain::logging::set_logger(log);
    log.info(
        log_module::STARTUP,
        &format!("=== RustVerse v{} startup ===", env!("CARGO_PKG_VERSION")),
    );

    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Exe dir: {:?}",
        paths.exe_dir()
    );
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Data dir: {:?}",
        paths.data_dir()
    );
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Log dir: {:?}",
        paths.log_dir()
    );
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Webview dir: {:?}",
        paths.webview_dir()
    );
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Logger initialized at {:?}",
        log.log_dir()
    );

    log.info(log_module::STARTUP, "Running DB migration check...");
    startup::migrate_db_to_data_dir();

    let db_path = paths.db_path().clone();
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Database path: {:?}",
        db_path
    );
    let db = open_or_create(&db_path).unwrap_or_else(|e| {
        dual_log!(
            log,
            "ERROR",
            log_module::STARTUP,
            "Failed to open database: {e}, falling back to in-memory"
        );
        // B1例外: 回退到内存库时构建失败仅意味着进程内存耗尽（分配失败），
        // run() 返回 () 无法用 ? 传播，此时继续运行已无意义。
        redb::Database::builder()
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .expect("in-memory database should always succeed")
    });
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Database opened successfully"
    );

    startup::try_migrate_from_toml(&db);
    ensure_version_in_db(&db);

    let app_state = AppState::new(db);

    crate::infrastructure::proxy::init_proxy_resolver_with_store(app_state.store.clone());

    let locale_scan_state = LocaleScanState::new();
    let webview_data_dir = paths.webview_dir().clone();

    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Webview data dir: {:?}",
        webview_data_dir
    );
    dual_log!(
        log,
        "INFO",
        log_module::STARTUP,
        "Log directory: {:?}",
        log.log_dir()
    );

    let log_for_setup = log;
    log.info(log_module::STARTUP, "Building Tauri application...");

    tauri::Builder::default()
        .setup(move |app| startup::setup(app, log_for_setup, webview_data_dir))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_prevent_default::init())
        .invoke_handler(tauri::generate_handler![
            check_env,
            refresh_process_path,
            get_log_dir,
            frontend_log,
            uninstall_rustup,
            install_rustup,
            cancel_background_task,
            is_background_task_running,
            invalidate_config_cache,
            reinit_terminal,
            restart_application,
            get_versions,
            get_config,
            list_toolchains,
            install_toolchain,
            uninstall_toolchain,
            set_default_toolchain,
            get_override,
            set_override,
            remove_override,
            list_overrides,
            list_components,
            add_component,
            remove_component,
            list_targets,
            add_target,
            remove_target,
            check_update,
            update_all,
            update_rustup,
            diag_network,
            download_manifests,
            list_cargo_plugins,
            search_plugins,
            install_plugin,
            uninstall_plugin,
            update_plugin,
            check_plugin_updates,
            list_env_vars,
            get_env_var,
            set_env_var,
            remove_env_var,
            update_env_var_meta,
            delete_env_var_meta,
            persist_env_var,
            remove_persisted_env_var,
            is_env_var_persisted,
            list_persisted_env_vars,
            get_locale,
            set_locale,
            list_available_locales,
            check_crm_installed,
            install_crm,
            crm_list,
            crm_current,
            crm_version,
            crm_use,
            crm_best,
            crm_default,
            crm_test,
            sync_from_manifests,
            list_hist_releases,
            search_hist_releases,
            count_hist_releases,
            // Settings
            get_settings,
            save_settings,
            // Notifications
            notify_list,
            notify_count,
            notify_create,
            notify_delete,
            notify_delete_all,
            notify_mark_read,
            notify_mark_unread,
            notify_unread_count,
            notification_delete_read_before,
            // Rustup Mirror
            list_rustup_mirror_sources,
            add_rustup_mirror_source,
            update_rustup_mirror_source,
            delete_rustup_mirror_source,
        ])
        .manage(app_state)
        .manage(locale_scan_state)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let should_minimize = (*state.store)
                    .get_settings()
                    .and_then(|json| {
                        serde_json::from_str::<crate::domain::settings::UserSettings>(&json).ok()
                    })
                    .map(|s| s.minimize_to_tray)
                    .unwrap_or(false);

                if should_minimize {
                    api.prevent_close();
                    if let Some(w) = window.get_webview_window(app_const::WINDOW_MAIN) {
                        w.hide().ok();
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        // B1例外: 启动致命错误 —— tauri 事件循环失败无法恢复，业界惯例 panic 终止进程。
        .expect("error while running tauri application");
}
