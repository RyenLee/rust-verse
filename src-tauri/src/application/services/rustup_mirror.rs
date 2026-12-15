//! Rustup mirror source management use cases.

use crate::domain::config_keys::keys;
use crate::domain::mirror::rustup_mirror;
use crate::domain::repository::ConfigRepository;
use crate::domain::toolchain::entity::RustupMirrorSource;

pub fn load_builtin_sources(store: &dyn ConfigRepository) -> Vec<RustupMirrorSource> {
    let json = store.get_config(keys::RUSTUP_MIRROR_BUILTIN);
    let sources: Vec<RustupMirrorSource> = match json {
        Some(s) => serde_json::from_str(&s).unwrap_or_default(),
        None => Vec::new(),
    };
    if !sources.is_empty() && sources.iter().any(|s| s.id.is_empty()) {
        let regenerated = rustup_mirror::get_builtin_sources();
        let _ = save_builtin_sources(store, regenerated.as_slice());
        return regenerated;
    }
    sources
}

pub fn load_custom_sources(store: &dyn ConfigRepository) -> Vec<RustupMirrorSource> {
    let json = store.get_config(keys::RUSTUP_MIRROR_CUSTOM);
    match json {
        Some(s) => serde_json::from_str(&s).unwrap_or_default(),
        None => Vec::new(),
    }
}

pub fn save_builtin_sources(
    store: &dyn ConfigRepository,
    sources: &[RustupMirrorSource],
) -> Result<(), String> {
    let json = serde_json::to_string(sources)
        .map_err(|e| format!("Failed to serialize builtin sources: {e}"))?;
    store
        .set_config(keys::RUSTUP_MIRROR_BUILTIN, &json)
        .map_err(|e| format!("Failed to save builtin sources: {e}"))
}

pub fn save_custom_sources(
    store: &dyn ConfigRepository,
    sources: &[RustupMirrorSource],
) -> Result<(), String> {
    let json = serde_json::to_string(sources)
        .map_err(|e| format!("Failed to serialize custom sources: {e}"))?;
    store
        .set_config(keys::RUSTUP_MIRROR_CUSTOM, &json)
        .map_err(|e| format!("Failed to save custom sources: {e}"))
}

pub fn add_rustup_mirror_source(
    store: &dyn ConfigRepository,
    name: String,
    dist_server: String,
    update_root: String,
) -> Result<RustupMirrorSource, String> {
    if name.trim().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    rustup_mirror::validate_url(&dist_server)?;
    rustup_mirror::validate_url(&update_root)?;

    let mut custom = load_custom_sources(store);
    let id = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let source = RustupMirrorSource {
        id: id.clone(),
        name: name.trim().to_string(),
        dist_server: dist_server.trim().to_string(),
        update_root: update_root.trim().to_string(),
        is_builtin: false,
    };
    custom.push(source.clone());
    save_custom_sources(store, &custom)?;
    Ok(source)
}

pub fn update_rustup_mirror_source(
    store: &dyn ConfigRepository,
    id: String,
    name: String,
    dist_server: String,
    update_root: String,
) -> Result<RustupMirrorSource, String> {
    if name.trim().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    rustup_mirror::validate_url(&dist_server)?;
    rustup_mirror::validate_url(&update_root)?;

    let mut custom = load_custom_sources(store);
    if let Some(pos) = custom.iter().position(|s| s.id == id) {
        let updated = RustupMirrorSource {
            id: id.clone(),
            name: name.trim().to_string(),
            dist_server: dist_server.trim().to_string(),
            update_root: update_root.trim().to_string(),
            is_builtin: false,
        };
        custom[pos] = updated.clone();
        save_custom_sources(store, &custom)?;
        return Ok(updated);
    }

    let mut builtin = load_builtin_sources(store);
    let pos = builtin
        .iter()
        .position(|s| s.id == id)
        .ok_or_else(|| format!("Source with id '{id}' not found"))?;

    let updated = RustupMirrorSource {
        id,
        name: name.trim().to_string(),
        dist_server: dist_server.trim().to_string(),
        update_root: update_root.trim().to_string(),
        is_builtin: false,
    };
    builtin.remove(pos);
    save_builtin_sources(store, &builtin)?;

    custom.push(updated.clone());
    save_custom_sources(store, &custom)?;
    Ok(updated)
}
