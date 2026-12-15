use std::sync::OnceLock;

use reqwest::Client;
use tauri::AppHandle;

use crate::domain::ports::{BoxFuture, HttpProbe, HttpProbeError};

static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

pub fn http_client() -> &'static Client {
    HTTP_CLIENT.get_or_init(|| {
        Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .pool_max_idle_per_host(2)
            .build()
            // B1例外: TLS/HTTP 后端构建失败属环境级错误；OnceLock 需返回 &'static Client，
            // 无法在不改变公开签名的前提下降级，且仅在首次调用时发生一次（启动期一次性）。
            .expect("failed to create HTTP client")
    })
}

impl HttpProbe for AppHandle {
    fn get<'a>(
        &'a self,
        url: &'a str,
        timeout_ms: u64,
    ) -> BoxFuture<'a, Result<(u16, String), HttpProbeError>> {
        Box::pin(probe_get(url, timeout_ms))
    }
}

/// One-shot GET with a per-request client (no proxy, tolerant TLS) — used by
/// the network diagnostics command.
async fn probe_get(url: &str, timeout_ms: u64) -> Result<(u16, String), HttpProbeError> {
    let client = Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .timeout(std::time::Duration::from_millis(timeout_ms))
        .build()
        .map_err(|e| HttpProbeError::Client(e.to_string()))?;

    match client.get(url).send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body = resp
                .text()
                .await
                .unwrap_or_else(|e| format!("(failed to read body: {e})"));
            Ok((status, body))
        }
        Err(e) => {
            let detail = if let Some(src) = std::error::Error::source(&e) {
                format!("{e} | source: {src}")
            } else {
                e.to_string()
            };
            Err(HttpProbeError::Request(detail))
        }
    }
}
