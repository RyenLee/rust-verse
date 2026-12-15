//! Historical release use cases.

use crate::domain::error::AppResult;
use crate::domain::ports::{HistReleaseReader, QueryCachePort};
use crate::domain::toolchain::constants::channel;
use crate::domain::toolchain::entity::{HistRelease, HistReleasePage};

/// Read releases for the given channel filter, sorted by date desc.
/// If `keyword` is provided, only releases whose version contains the keyword are collected.
/// Returns a page slice [offset..offset+limit].
///
/// P1: Uses QueryCache to avoid re-reading the database on every page turn.
/// The full sorted list is cached per (channel, keyword) combination.
pub fn read_releases_slice(
    reader: &dyn HistReleaseReader,
    cache: &dyn QueryCachePort,
    channel_filter: Option<&str>,
    keyword: Option<&str>,
    offset: u64,
    limit: u64,
) -> AppResult<HistReleasePage> {
    // Build cache key
    let cache_key = format!(
        "hist_releases:{}:{}",
        channel_filter.unwrap_or("all"),
        keyword.unwrap_or("")
    );

    // Try cache first
    let releases: Vec<HistRelease> = if let Some(cached_json) = cache.get(&cache_key) {
        serde_json::from_str(&cached_json).unwrap_or_else(|_| Vec::new())
    } else {
        let channels: Vec<&str> = if let Some(ch) = channel_filter {
            vec![ch]
        } else {
            channel::ALL.to_vec()
        };
        let releases = reader.read_releases(&channels, keyword)?;
        // Cache the full sorted list
        if let Ok(json) = serde_json::to_string(&releases) {
            cache.set(cache_key, json);
        }
        releases
    };

    let total = releases.len() as u64;
    let items = releases
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect::<Vec<_>>();
    let has_more = offset + limit < total;
    Ok(HistReleasePage {
        items,
        total,
        has_more,
    })
}

/// Count releases for the given channel filter.
pub fn count_hist_releases(
    reader: &dyn HistReleaseReader,
    channel: Option<&str>,
) -> AppResult<u64> {
    let channels: Vec<&str> = if let Some(ch) = channel {
        vec![ch]
    } else {
        channel::ALL.to_vec()
    };
    reader.count_releases(&channels)
}
