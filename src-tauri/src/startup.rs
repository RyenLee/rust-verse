//! Startup helpers — DB/config migration, notification cleanup, and Tauri setup assembly.

use crate::domain::toolchain::constants::{
    app as app_const, event_name, file_name, log_module, tray, tray_menu,
};
use crate::infrastructure::app_paths;
use crate::infrastructure::db::migrate_from_toml;
use crate::infrastructure::logger;
use crate::interfaces::commands::manifest::startup_sync_manifests;
use crate::interfaces::commands::rustup_mirror::init_rustup_mirror_sources;
use crate::state::AppState;
use tauri::{
    Emitter, Manager, WebviewUrl, WebviewWindowBuilder,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

pub(crate) fn migrate_db_to_data_dir() {
    let paths = app_paths::app_paths();
    let exe_dir = paths.exe_dir();
    let db_file = format!("{}.{}", paths.db_name(), paths.db_type());

    let old_path = exe_dir.join(&db_file);
    if !old_path.exists() {
        return;
    }

    let data_dir = paths.data_dir();
    let new_path = data_dir.join(&db_file);
    if new_path.exists() {
        return;
    }

    std::fs::create_dir_all(data_dir).ok();
    match std::fs::rename(&old_path, &new_path) {
        Ok(()) => logger::logger().info(
            log_module::STARTUP,
            &format!("Migrated database: {:?} -> {:?}", old_path, new_path),
        ),
        Err(e) => logger::logger().warn(
            log_module::STARTUP,
            &format!("Warning: failed to move database to data/ dir: {e}; will use old location"),
        ),
    }
}

pub(crate) fn try_migrate_from_toml(db: &redb::Database) {
    let exe_dir = app_paths::app_paths().exe_dir().clone();

    let toml_path = exe_dir.join(file_name::CONFIG_TOML);
    if !toml_path.exists() {
        return;
    }

    match migrate_from_toml(db, &toml_path) {
        Ok(true) => {
            let migrated = exe_dir.join(file_name::CONFIG_TOML_MIGRATED);
            let _ = std::fs::remove_file(&migrated);
            let _ = std::fs::rename(&toml_path, &migrated);
            logger::logger().info(
                log_module::STARTUP,
                &format!(
                    "Migrated config.toml -> {}.{}",
                    app_paths::app_paths().db_name(),
                    app_paths::app_paths().db_type()
                ),
            );
        }
        Ok(false) => logger::logger().info(
            log_module::STARTUP,
            "config.toml exists but matches defaults, skipping migration",
        ),
        Err(e) => logger::logger().warn(
            log_module::STARTUP,
            &format!("Warning: config.toml migration failed: {e}"),
        ),
    }
}

pub(crate) fn run_notification_cleanup(
    store: &dyn crate::domain::repository::DataStore,
    app: &tauri::AppHandle,
) {
    let minutes = match store.get_settings() {
        Some(json) => serde_json::from_str::<crate::domain::settings::UserSettings>(&json)
            .map(|s| s.notifications.auto_cleanup_minutes)
            .unwrap_or(0),
        None => 0,
    };

    if minutes == 0 {
        return;
    }

    let cutoff_ms = crate::domain::base::time::chrono_now_ms() - (minutes as i64) * 60 * 1000;

    match store.notification_delete_read_before(cutoff_ms) {
        Ok(deleted) if deleted > 0 => {
            logger::logger().info(
                log_module::CLEANUP,
                &format!(
                    "Auto-deleted {deleted} expired read notifications (threshold: {minutes} min)"
                ),
            );
            let _ = app.emit(event_name::NOTIFICATION_CLEANUP, deleted);
        }
        Ok(_) => {}
        Err(e) => {
            logger::logger().error(
                log_module::CLEANUP,
                &format!("Failed to auto-delete expired notifications: {e}"),
            );
        }
    }
}

pub fn setup(
    app: &mut tauri::App,
    log_for_setup: &logger::FileLogger,
    webview_data_dir: std::path::PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    log_for_setup.info(log_module::SETUP, "Tauri setup started");

    let main_window = WebviewWindowBuilder::new(
        app,
        app_const::WINDOW_MAIN,
        WebviewUrl::App(app_const::FRONTEND_URL.into()),
    )
    .title(app_const::TITLE)
    .inner_size(975.0, 975.0)
    .min_inner_size(768.0, 890.0)
    .resizable(true)
    .data_directory(webview_data_dir)
    .build();

    match main_window {
        Ok(_) => log_for_setup.info(log_module::SETUP, "Main window created successfully"),
        Err(e) => log_for_setup.error(
            log_module::SETUP,
            &format!("Failed to create main window: {e}"),
        ),
    }

    #[cfg(desktop)]
    {
        app.handle()
            .plugin(tauri_plugin_updater::Builder::new().build())?;
    }

    // ── System Tray ──
    let quit = MenuItem::with_id(
        app,
        tray::MENU_QUIT,
        tray_menu::LABEL_QUIT,
        true,
        None::<&str>,
    )?;
    let show = MenuItem::with_id(
        app,
        tray::MENU_SHOW,
        tray_menu::LABEL_SHOW,
        true,
        None::<&str>,
    )?;
    let tray_menu = Menu::with_items(app, &[&show, &quit])?;

    let tray_icon = app.default_window_icon().cloned();

    let mut builder = TrayIconBuilder::new()
        .menu(&tray_menu)
        .show_menu_on_left_click(true)
        .tooltip(app_const::TITLE);

    if let Some(icon) = tray_icon {
        builder = builder.icon(icon);
    }

    let _tray = builder
        .on_menu_event(move |app, event| match event.id().0.as_str() {
            tray::MENU_QUIT => {
                app.exit(0);
            }
            tray::MENU_SHOW => {
                if let Some(window) = app.get_webview_window(app_const::WINDOW_MAIN) {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            _ => {}
        })
        .build(app)?;

    // ── Close-to-tray handler ──
    if let Some(window) = app.get_webview_window(app_const::WINDOW_MAIN) {
        let app_handle = app.handle().clone();
        let window_for_event = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = app_handle.state::<AppState>();
                let should_minimize = match (*state.store).get_settings() {
                    Some(json) => {
                        serde_json::from_str::<crate::domain::settings::UserSettings>(&json)
                            .map(|s| s.minimize_to_tray)
                            .unwrap_or(false)
                    }
                    None => false,
                };
                if should_minimize {
                    api.prevent_close();
                    let _ = window_for_event.hide();
                }
            }
        });
    }

    #[cfg(debug_assertions)]
    {
        // DevTools auto-open disabled — use pnpm tauri dev for debugging
        // let window = tauri::Manager::get_webview_window(app, "main").unwrap();
        // window.open_devtools();
    }
    log_for_setup.info(log_module::SETUP, "Tauri setup completed");

    // ── Start periodic notification auto-cleanup task ──
    {
        let app_handle = app.handle().clone();
        let state = app_handle.state::<AppState>();
        let store = state.store.clone();
        let running_clone = state.notif_cleanup_running.clone();
        std::thread::spawn(move || {
            run_notification_cleanup(&*store, &app_handle);
            while running_clone.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_secs(5 * 60));
                if !running_clone.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                run_notification_cleanup(&*store, &app_handle);
            }
        });
    }

    // ── Start background cache cleanup task ──
    {
        let query_cache = app.handle().state::<AppState>().query_cache.clone();
        query_cache.spawn_cleanup_task();
    }

    // ── Start background histver sync (all 3 channels) via manifests.txt ──
    {
        let db = app.handle().state::<AppState>().db.clone();
        startup_sync_manifests(db);
    }

    // ── Init rustup mirror sources (seed built-in on first run) ──
    {
        let state = app.handle().state::<AppState>();
        init_rustup_mirror_sources(&state);
    }

    Ok(())
}
