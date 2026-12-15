//! HistReleaseReader — redb-backed implementation of the histver read port.
//!
//! The redb table access that used to live in `application::services::histver`
//! is moved here verbatim, so the application layer only sees the domain port.

use redb::{Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition};

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::HistReleaseReader;
use crate::domain::toolchain::constants::{channel, table_name};
use crate::domain::toolchain::entity::HistRelease;

const TABLE_STABLE: TableDefinition<&str, &str> = TableDefinition::new(table_name::HISTVER_STABLE);
const TABLE_BETA: TableDefinition<&str, &str> = TableDefinition::new(table_name::HISTVER_BETA);
const TABLE_NIGHTLY: TableDefinition<&str, &str> =
    TableDefinition::new(table_name::HISTVER_NIGHTLY);

impl HistReleaseReader for Database {
    /// Read releases for the given channels, sorted by date desc.
    /// If `keyword` is provided, only releases whose version contains the
    /// keyword (case-insensitive) are collected.
    fn read_releases(
        &self,
        channels: &[&str],
        keyword: Option<&str>,
    ) -> AppResult<Vec<HistRelease>> {
        let lower = keyword.map(|k| k.to_lowercase());
        let read_tx = self
            .begin_read()
            .map_err(|e| AppError::Command(format!("Failed to begin read transaction: {}", e)))?;
        let mut releases = Vec::new();
        for &ch in channels {
            let table_def = match ch {
                channel::STABLE => TABLE_STABLE,
                channel::BETA => TABLE_BETA,
                channel::NIGHTLY => TABLE_NIGHTLY,
                _ => continue,
            };
            let table = match read_tx.open_table(table_def) {
                Ok(t) => t,
                Err(e) => {
                    if e.to_string().contains("does not exist") {
                        continue;
                    }
                    return Err(AppError::Command(format!(
                        "Failed to open histver table for {}: {}",
                        ch, e
                    )));
                }
            };
            for result in table
                .iter()
                .map_err(|e| AppError::Command(format!("Failed to iterate releases: {}", e)))?
            {
                let (key, value) = result.map_err(|e| {
                    AppError::Command(format!("Failed to read release entry: {}", e))
                })?;
                let version = value.value().to_string();
                if let Some(ref kw) = lower
                    && !version.to_lowercase().contains(kw)
                {
                    continue;
                }
                releases.push(HistRelease {
                    version,
                    date: key.value().to_string(),
                    channel: ch.to_string(),
                })
            }
        }
        releases.sort_by(|a, b| b.date.cmp(&a.date));
        Ok(releases)
    }

    /// Count releases in db for the given channels.
    fn count_releases(&self, channels: &[&str]) -> AppResult<u64> {
        let read_tx = db_begin_read(self)?;
        let mut count = 0u64;
        for &ch in channels {
            let table_def = match ch {
                channel::STABLE => TABLE_STABLE,
                channel::BETA => TABLE_BETA,
                channel::NIGHTLY => TABLE_NIGHTLY,
                _ => continue,
            };
            let table = match read_tx.open_table(table_def) {
                Ok(t) => t,
                Err(e) => {
                    if e.to_string().contains("does not exist") {
                        continue;
                    }
                    return Err(AppError::Command(format!(
                        "Failed to open histver table for {}: {}",
                        ch, e
                    )));
                }
            };
            count += table
                .len()
                .map_err(|e| AppError::Command(format!("Failed to count releases: {}", e)))?;
        }
        Ok(count)
    }
}

fn db_begin_read(db: &Database) -> AppResult<redb::ReadTransaction> {
    db.begin_read()
        .map_err(|e| AppError::Command(format!("Failed to begin read transaction: {}", e)))
}
