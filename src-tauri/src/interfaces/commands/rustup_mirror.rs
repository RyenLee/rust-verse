use crate::application::services::rustup_mirror as rustup_mirror_svc;
use crate::domain::config_keys::keys;
use crate::domain::mirror::rustup_mirror;
use crate::domain::toolchain::entity::RustupMirrorSource;
use crate::state::AppState;

pub fn init_rustup_mirror_sources(state: &AppState) {
    if (*state.store)
        .get_config(keys::RUSTUP_MIRROR_BUILTIN)
        .is_some()
    {
        return;
    }
    let sources = rustup_mirror::get_builtin_sources();
    if let Ok(json) = serde_json::to_string(&sources) {
        let _ = (*state.store).set_config(keys::RUSTUP_MIRROR_BUILTIN, &json);
    }
}

#[tauri::command]
pub fn list_rustup_mirror_sources(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<RustupMirrorSource>, String> {
    let builtin = rustup_mirror_svc::load_builtin_sources(&*state.store);
    let mut custom = rustup_mirror_svc::load_custom_sources(&*state.store);
    let mut all = builtin;
    all.append(&mut custom);
    Ok(all)
}

#[tauri::command]
pub fn add_rustup_mirror_source(
    state: tauri::State<'_, AppState>,
    name: String,
    dist_server: String,
    update_root: String,
) -> Result<RustupMirrorSource, String> {
    rustup_mirror_svc::add_rustup_mirror_source(&*state.store, name, dist_server, update_root)
}

#[tauri::command]
pub fn update_rustup_mirror_source(
    state: tauri::State<'_, AppState>,
    id: String,
    name: String,
    dist_server: String,
    update_root: String,
) -> Result<RustupMirrorSource, String> {
    rustup_mirror_svc::update_rustup_mirror_source(
        &*state.store,
        id,
        name,
        dist_server,
        update_root,
    )
}

#[tauri::command]
pub fn delete_rustup_mirror_source(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let mut custom = rustup_mirror_svc::load_custom_sources(&*state.store);
    if let Some(pos) = custom.iter().position(|s| s.id == id) {
        custom.remove(pos);
        return rustup_mirror_svc::save_custom_sources(&*state.store, &custom);
    }

    let mut builtin = rustup_mirror_svc::load_builtin_sources(&*state.store);
    let pos = builtin
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| format!("Source with id '{id}' not found"))?;
    builtin.remove(pos);
    rustup_mirror_svc::save_builtin_sources(&*state.store, &builtin)
}
