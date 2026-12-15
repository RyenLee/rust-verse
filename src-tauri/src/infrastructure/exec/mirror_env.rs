use std::sync::{Arc, Mutex, OnceLock};
use tokio::process::Command;

use crate::domain::toolchain::constants::rustup_mirror_var;

type MirrorEnvCache = Mutex<Option<Arc<Vec<(String, String)>>>>;

static MIRROR_ENV_CACHE: OnceLock<MirrorEnvCache> = OnceLock::new();

fn get_cached_mirror_env() -> Arc<Vec<(String, String)>> {
    let cache = MIRROR_ENV_CACHE.get_or_init(|| Mutex::new(None));
    // Fast path: return the cached value if another thread already filled it.
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(v) = guard.as_ref() {
            return Arc::clone(v);
        }
    }
    // Build entries outside the lock — registry reads are blocking I/O and
    // must not run while holding the cache mutex.
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut entries = Vec::new();
    for &var_name in rustup_mirror_var::ALL {
        if std::env::var(var_name).is_ok() {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            let value = crate::infrastructure::system::env::read_user_env_var(var_name)
                .or_else(|| crate::infrastructure::system::env::read_system_env_var(var_name));
            if let Some(val) = value {
                entries.push((var_name.to_string(), val));
            }
        }
    }
    // Single write under the lock (double-checked: keep a concurrent fill).
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(Arc::new(entries));
    }
    match guard.as_ref() {
        Some(v) => Arc::clone(v),
        // Degraded: no cached env entries to inject (unreachable after population).
        None => Arc::new(Vec::new()),
    }
}

pub fn invalidate_mirror_env_cache() {
    if let Some(cache) = MIRROR_ENV_CACHE.get() {
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Inject `RUSTUP_DIST_SERVER` and `RUSTUP_UPDATE_ROOT` into a child process
/// if they are set in the Windows Registry (user or system level) but not
/// already present in the current process environment.
///
/// Results are cached after the first Windows Registry read to avoid
/// repeated I/O on every subprocess spawn.
pub(super) fn inject_rustup_mirror_env(cmd: &mut Command) {
    for (var_name, value) in get_cached_mirror_env().iter() {
        cmd.env(var_name, value);
    }
}
