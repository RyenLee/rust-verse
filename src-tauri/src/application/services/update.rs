//! Toolchain update & network diagnostics use cases.

use crate::application::task_state::TaskState;
use crate::domain::error::{AppError, AppResult};
use crate::domain::logging;
use crate::domain::notification::{Category, NotificationKey, Priority};
use crate::domain::ports::{
    CommandRunner, HttpProbe, HttpProbeError, Notifier, QueryCachePort, StreamingRun,
};
use crate::domain::toolchain::constants::{log_module, page_route};
use crate::domain::toolchain::entity::{
    EventsConfigValues, NetworkDiagResult, ParsingConfigValues, UpdateInfo,
};
use crate::domain::toolchain::parsing;

/// Check for available updates with a configurable timeout.
///
/// Results are cached for the duration of the global QueryCache TTL (60s)
/// to avoid repeated network requests when the user navigates back and forth.
/// The cache is invalidated automatically after any toolchain install/uninstall
/// or update operation.
pub async fn check_update(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    parsing_cfg: &ParsingConfigValues,
    timeout_secs: u64,
    rustup_path: &str,
) -> AppResult<Vec<UpdateInfo>> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    let cache_key = format!("update_check:{}", rustup_path);
    if let Some(cached_json) = cache.get(&cache_key)
        && let Ok(updates) = serde_json::from_str::<Vec<UpdateInfo>>(&cached_json)
    {
        return Ok(updates);
    }

    let output = runner
        .run_allow_codes(rustup_path, &["check"], timeout_secs, &[100])
        .await?;
    logging::logger().debug(
        log_module::UPDATE,
        &format!("[check_update] raw rustup check output:\n{output}"),
    );

    let updates = parsing::parse_check_update(
        &output,
        &parsing_cfg.status_separator,
        &parsing_cfg.up_to_date,
        &parsing_cfg.update_available,
        &parsing_cfg.version_separator,
    );

    if let Ok(json) = serde_json::to_string(&updates) {
        cache.set(cache_key, json);
    }

    // ── Notification: updates available ──
    let pending: Vec<_> = updates.iter().filter(|u| !u.up_to_date).collect();
    if !pending.is_empty() {
        let names: Vec<&str> = pending.iter().map(|u| u.toolchain.as_str()).collect();
        let count_str = pending.len().to_string();
        let names_str = names.join(", ");
        notifier.notify(
            Category::Update,
            Priority::High,
            NotificationKey::ToolchainUpdatesAvailable,
            &[("count", &count_str), ("names", &names_str)],
            Some(page_route::TOOLCHAINS),
        );
    }

    Ok(updates)
}

/// Update all toolchains with streaming output and retry support.
#[allow(clippy::too_many_arguments)]
pub async fn update_all(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    max_retries: u32,
    retry_delay_ms: u64,
    rustup_path: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    // ── Set running flag & reset cancel flag ──
    {
        let mut running = task.running.lock().unwrap_or_else(|e| e.into_inner());
        if *running {
            return Err(AppError::Command(
                "Another installation or update task is already in progress.".to_string(),
            ));
        }
        *running = true;
    }
    task.cancel_flag
        .store(false, std::sync::atomic::Ordering::SeqCst);

    let result = runner
        .run_streaming_retry(
            StreamingRun {
                program: rustup_path,
                args: &["update"],
                locale_key,
                log_event: &events.update_log,
                finished_event: &events.update_finished,
                timeout_secs: 600,
                cancel: task,
            },
            max_retries,
            retry_delay_ms,
        )
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
    cache.invalidate_all();

    match result {
        Ok(()) => {
            notifier.notify(
                Category::Update,
                Priority::High,
                NotificationKey::ToolchainsUpdated,
                &[],
                Some(page_route::TOOLCHAINS),
            );
            Ok(())
        }
        Err(e) => {
            notifier.notify(
                Category::Operation,
                Priority::High,
                NotificationKey::ToolchainUpdateFailed,
                &[("error", &format!("{e}"))],
                Some(page_route::TOOLCHAINS),
            );
            Err(e)
        }
    }
}

/// Update rustup itself with streaming output and retry support.
#[allow(clippy::too_many_arguments)]
pub async fn update_rustup(
    runner: &dyn CommandRunner,
    notifier: &dyn Notifier,
    cache: &dyn QueryCachePort,
    task: &TaskState,
    events: &EventsConfigValues,
    locale_key: &str,
    max_retries: u32,
    retry_delay_ms: u64,
    rustup_path: &str,
) -> AppResult<()> {
    parsing::validate_rust_binary(rustup_path).map_err(AppError::Command)?;

    // ── Set running flag & reset cancel flag ──
    {
        let mut running = task.running.lock().unwrap_or_else(|e| e.into_inner());
        if *running {
            return Err(AppError::Command(
                "Another installation or update task is already in progress.".to_string(),
            ));
        }
        *running = true;
    }
    task.cancel_flag
        .store(false, std::sync::atomic::Ordering::SeqCst);

    let result = runner
        .run_streaming_retry(
            StreamingRun {
                program: rustup_path,
                args: &["self", "update"],
                locale_key,
                log_event: &events.update_log,
                finished_event: &events.update_finished,
                timeout_secs: 300,
                cancel: task,
            },
            max_retries,
            retry_delay_ms,
        )
        .await;

    // ── Clear running flag ──
    *task.running.lock().unwrap_or_else(|e| e.into_inner()) = false;
    cache.invalidate_all();

    match result {
        Ok(()) => {
            notifier.notify(
                Category::Update,
                Priority::High,
                NotificationKey::RustupUpdated,
                &[],
                Some(page_route::TOOLCHAINS),
            );
            Ok(())
        }
        Err(e) => {
            notifier.notify(
                Category::Operation,
                Priority::High,
                NotificationKey::RustupUpdateFailed,
                &[("error", &format!("{e}"))],
                Some(page_route::TOOLCHAINS),
            );
            Err(e)
        }
    }
}

/// Test network connectivity to the update server for diagnostics.
pub async fn diag_network(
    probe: &dyn HttpProbe,
    notifier: &dyn Notifier,
) -> AppResult<NetworkDiagResult> {
    let start = std::time::Instant::now();
    let diag_timeout = std::time::Duration::from_secs(10);

    // 1. DNS test — GitHub
    let dns = match tokio::net::lookup_host("github.com:443").await {
        Ok(addrs) => {
            let list: Vec<String> = addrs.map(|a| a.to_string()).collect();
            format!(
                "OK: {} addresses resolved ({})",
                list.len(),
                list.join(", ")
            )
        }
        Err(e) => format!("FAIL: {e}"),
    };

    // 2. TCP test — GitHub (with explicit timeout)
    let tcp = match tokio::time::timeout(
        diag_timeout,
        tokio::net::TcpStream::connect("github.com:443"),
    )
    .await
    {
        Ok(Ok(_)) => "OK: TCP connection succeeded".to_string(),
        Ok(Err(e)) => format!("FAIL: {e}"),
        Err(_) => "FAIL: connection timed out (10s)".to_string(),
    };

    // 3. HTTP test — GitHub update server
    let url = "https://github.com/RyenLee/rust-verse/releases/latest/download/latest.json";
    let (http, http_status, http_body) = match probe.get(url, diag_timeout.as_millis() as u64).await
    {
        Ok((status, body)) => {
            let snippet: String = body.chars().take(500).collect();
            (format!("OK: HTTP {}", status), Some(status), Some(snippet))
        }
        Err(HttpProbeError::Client(e)) => return Err(AppError::Command(e)),
        Err(HttpProbeError::Request(detail)) => (format!("FAIL: {detail}"), None, None),
    };

    let elapsed_ms = start.elapsed().as_millis() as u64;
    let github_reachable = http_status.is_some();

    // 4. Generate conclusion with actionable advice
    let dns_ok = dns.starts_with("OK");
    let tcp_ok = tcp.starts_with("OK");
    let http_ok = http.starts_with("OK");

    let conclusion = if http_ok {
        "All tests passed — the update server is reachable.".to_string()
    } else if dns_ok && !tcp_ok {
        "DNS resolved successfully but TCP connection to GitHub was blocked. \
This typically means your network restricts access to GitHub (common in mainland China). \
Suggestions: (1) Use a proxy/VPN to access GitHub; \
(2) Configure proxy in Settings → Proxy; \
(3) If you have a local mirror or corporate network, ensure GitHub IPs are whitelisted."
            .to_string()
    } else if !dns_ok {
        "DNS resolution failed — your network cannot resolve github.com. \
Please check your DNS settings or try using a public DNS server (e.g., 114.114.114.114 or 8.8.8.8)."
            .to_string()
    } else if dns_ok && tcp_ok && !http_ok {
        "TCP connected but HTTPS request failed. This may indicate a TLS/SSL issue or \
an HTTP-level proxy blocking the connection. Check your system proxy settings and firewall rules."
            .to_string()
    } else {
        "Network diagnostic completed. See individual test results above for details.".to_string()
    };

    if !github_reachable {
        notifier.notify(
            Category::Operation,
            Priority::High,
            NotificationKey::NetworkDiagFailed,
            &[],
            Some(page_route::ABOUT),
        );
    }

    Ok(NetworkDiagResult {
        success: github_reachable,
        dns,
        tcp,
        http,
        http_status,
        http_body,
        elapsed_ms,
        conclusion,
    })
}
