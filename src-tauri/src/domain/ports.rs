//! Ports — trait abstractions consumed by application services.
//!
//! Implemented at the infrastructure edge so that application code never
//! references `infrastructure::exec` / `query_cache` / `notifier` directly:
//! - [`CommandRunner`] — implemented for the Tauri `AppHandle` in `exec`
//! - [`QueryCachePort`] — implemented for `QueryCache` in `query_cache`
//! - [`Notifier`] — implemented for the Tauri `AppHandle` in `notifier`
//! - [`CancelHandle`] — implemented for `TaskState` in `application::task_state`
//! - [`HistReleaseReader`] — implemented for `redb::Database` in `persistence`
//! - [`HttpProbe`] — implemented for the Tauri `AppHandle` in `http_client`

use std::future::Future;
use std::pin::Pin;

use crate::domain::error::AppResult;
use crate::domain::notification::{Category, NotifParam, NotificationKey, Priority};
use crate::domain::toolchain::entity::HistRelease;

/// Boxed future used by async port methods (std-only; no tokio in domain).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Cancellation signal for long-running streaming commands.
pub trait CancelHandle: Send + Sync {
    /// Whether cancellation has been requested (flag check).
    fn is_cancelled(&self) -> bool;
    /// Future that resolves when cancellation is requested.
    fn cancelled(&self) -> BoxFuture<'_, ()>;
}

/// Streaming run request — progress event names and cancellation.
pub struct StreamingRun<'a> {
    pub program: &'a str,
    pub args: &'a [&'a str],
    pub locale_key: &'a str,
    pub log_event: &'a str,
    pub finished_event: &'a str,
    pub timeout_secs: u64,
    pub cancel: &'a dyn CancelHandle,
}

/// Port for running external processes (rustup / cargo / crm).
pub trait CommandRunner: Send + Sync {
    /// Run a command, requiring exit code 0, returning stdout.
    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout_secs: u64,
    ) -> BoxFuture<'a, AppResult<String>>;

    /// Run a command treating extra exit codes as success (e.g. `rustup check` = 100).
    fn run_allow_codes<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout_secs: u64,
        allow_codes: &'a [i32],
    ) -> BoxFuture<'a, AppResult<String>>;

    /// Run a command in a specific working directory.
    fn run_with_cwd<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        cwd: &'a str,
        timeout_secs: u64,
    ) -> BoxFuture<'a, AppResult<String>>;

    /// Run a command without a timeout, waiting until the process exits.
    ///
    /// Used for flows that block on user interaction (e.g. a UAC prompt),
    /// where any fixed timeout would be arbitrary.
    fn run_no_timeout<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
    ) -> BoxFuture<'a, AppResult<String>>;

    /// Run a streaming command with progress events and cancellation.
    fn run_streaming<'a>(&'a self, req: StreamingRun<'a>) -> BoxFuture<'a, AppResult<()>>;

    /// Streaming run with retries between attempts.
    fn run_streaming_retry<'a>(
        &'a self,
        req: StreamingRun<'a>,
        max_retries: u32,
        retry_delay_ms: u64,
    ) -> BoxFuture<'a, AppResult<()>>;

    /// Invalidate the cached mirror environment after env changes.
    fn invalidate_mirror_env_cache(&self);
}

/// In-memory query cache port.
pub trait QueryCachePort: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: String, value: String);
    fn invalidate_all(&self);
}

/// Notification port — persist + push a user notification.
pub trait Notifier: Send + Sync {
    fn notify(
        &self,
        category: Category,
        priority: Priority,
        key: NotificationKey,
        params: &[NotifParam],
        action_route: Option<&str>,
    ) -> Option<u64>;
}

/// Read-only port over the historical release (histver) tables.
///
/// Implemented by the infrastructure persistence layer (redb), so the
/// application layer never touches the database directly.
pub trait HistReleaseReader: Send + Sync {
    /// Read releases for the given channels, sorted by date descending.
    /// When `keyword` is provided, only releases whose version contains it
    /// (case-insensitive) are returned.
    fn read_releases(
        &self,
        channels: &[&str],
        keyword: Option<&str>,
    ) -> AppResult<Vec<HistRelease>>;

    /// Count releases for the given channels.
    fn count_releases(&self, channels: &[&str]) -> AppResult<u64>;
}

/// Error classification for [`HttpProbe::get`].
pub enum HttpProbeError {
    /// The HTTP client could not be constructed — abort the caller.
    Client(String),
    /// The request failed at the transport level; the message already
    /// includes any underlying source detail.
    Request(String),
}

/// Port for one-shot HTTP requests used by network diagnostics.
pub trait HttpProbe: Send + Sync {
    /// GET `url` with a `timeout_ms` budget; returns the status code and
    /// the full response body.
    fn get<'a>(
        &'a self,
        url: &'a str,
        timeout_ms: u64,
    ) -> BoxFuture<'a, Result<(u16, String), HttpProbeError>>;
}
