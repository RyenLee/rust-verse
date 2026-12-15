//! Historical release commands — thin forwarding layer.
//!
//! All business logic lives in `application::services::histver`.

use tauri::State;

use crate::application::services::histver as histver_svc;
use crate::domain::error::AppResult;
use crate::state::AppState;

// Re-export for backward compatibility
#[allow(unused_imports)]
pub use crate::domain::toolchain::entity::HistRelease;
use crate::domain::toolchain::entity::HistReleasePage;

const PAGE_SIZE: u64 = 50;

/// Read releases from db for the given channel filter, sorted by date desc.
/// Returns a page slice [offset..offset+limit].
#[tauri::command]
pub fn list_hist_releases(
    state: State<'_, AppState>,
    channel: Option<String>,
    offset: Option<u64>,
    limit: Option<u64>,
) -> AppResult<HistReleasePage> {
    histver_svc::read_releases_slice(
        &*state.db,
        &*state.query_cache,
        channel.as_deref(),
        None,
        offset.unwrap_or(0),
        limit.unwrap_or(PAGE_SIZE),
    )
}

/// Search releases whose version contains the keyword, sorted by date desc.
#[tauri::command]
pub fn search_hist_releases(
    state: State<'_, AppState>,
    keyword: String,
    channel: Option<String>,
    offset: Option<u64>,
    limit: Option<u64>,
) -> AppResult<HistReleasePage> {
    histver_svc::read_releases_slice(
        &*state.db,
        &*state.query_cache,
        channel.as_deref(),
        Some(&keyword),
        offset.unwrap_or(0),
        limit.unwrap_or(PAGE_SIZE),
    )
}

/// Count releases for the given channel filter.
#[tauri::command]
pub fn count_hist_releases(state: State<'_, AppState>, channel: Option<String>) -> AppResult<u64> {
    histver_svc::count_hist_releases(&*state.db, channel.as_deref())
}
