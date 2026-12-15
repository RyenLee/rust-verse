mod cmd;
mod mirror_env;

pub use self::mirror_env::invalidate_mirror_env_cache;

use tauri::{AppHandle, Emitter};

use crate::domain::error::{AppError, AppResult};
use crate::domain::ports::{BoxFuture, CancelHandle, CommandRunner, StreamingRun};
use crate::domain::toolchain::constants::{error_pattern, locale};

use self::cmd::{init_command_from_path, resolve_binary, spawn_line_reader};

/// Execute a command with `LC_ALL=C` and capture its combined output.
///
/// Sets `LC_ALL=C` to ensure consistent output format across locales,
/// which is critical for reliable parsing of `rustup`/`cargo` output.
///
/// If the command does not complete within `timeout_secs`, `AppError::Timeout` is returned.
pub async fn run_command(bin: &str, args: &[&str], timeout_secs: u64) -> AppResult<String> {
    run_command_inner(bin, args, Some(timeout_secs)).await
}

/// Execute a command without a timeout, capturing its combined output.
///
/// Used for flows that block on user interaction (e.g. a UAC prompt),
/// where any fixed timeout would be arbitrary.
pub async fn run_command_no_timeout(bin: &str, args: &[&str]) -> AppResult<String> {
    run_command_inner(bin, args, None).await
}

/// Shared body of [`run_command`] and [`run_command_no_timeout`].
async fn run_command_inner(
    bin: &str,
    args: &[&str],
    timeout_secs: Option<u64>,
) -> AppResult<String> {
    let resolved = resolve_binary(bin);
    let mut cmd = init_command_from_path(&resolved, args, locale::LC_C);

    let output = match timeout_secs {
        Some(secs) => tokio::time::timeout(std::time::Duration::from_secs(secs), cmd.output())
            .await
            .map_err(|elapsed| {
                AppError::Timeout(format!(
                    "command '{bin}' timed out after {secs}s: {elapsed}"
                ))
            })?,
        None => cmd.output().await,
    };

    match output {
        Ok(output) => {
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let code = output.status.code().unwrap_or(-1);
                Err(AppError::Command(format!(
                    "'{bin}' exited with code {code}: {stderr}"
                )))
            }
        }
        Err(e) => {
            let raw = e.to_string();
            if raw.contains(error_pattern::PROGRAM_NOT_FOUND)
                || raw.contains(error_pattern::FILE_NOT_FOUND)
                || raw.contains(error_pattern::NO_SUCH_FILE)
            {
                Err(AppError::BinaryNotFound(format!(
                    "'{bin}' not found in PATH or ~/.cargo/bin. Please install it first."
                )))
            } else if raw.contains(error_pattern::OS_ERROR_448)
                || raw.contains(error_pattern::OS_ERROR_448_SHORT)
            {
                Err(AppError::Command(format!(
                    "failed to execute '{bin}': Windows security blocked execution (os error 448 - untrusted mount point). \
                    This is usually caused by Windows Controlled Folder Access. Try adding the Rust toolchain \
                    directory (D:\\Rust) or this application to Windows Defender exclusions, or add the app to \
                    Controlled Folder Access allowed apps. Original error: {raw}"
                )))
            } else {
                Err(AppError::Command(format!(
                    "failed to execute '{bin}': {raw}"
                )))
            }
        }
    }
}

/// Execute a command with a timeout (in seconds).
///
/// Delegates to `run_command` with the specified timeout.
/// Kept for backward compatibility with callers that explicitly set timeout.
/// Execute a command with a timeout, allowing specific exit codes as success.
///
/// Some commands like `rustup check` use non-zero exit codes to indicate
/// specific states (e.g., exit code 100 means "updates available").
/// This function treats the specified exit codes as successful.
pub async fn run_command_with_timeout_allow_codes(
    bin: &str,
    args: &[&str],
    timeout_secs: u64,
    allowed_codes: &[i32],
) -> AppResult<String> {
    let resolved = resolve_binary(bin);
    let mut cmd = init_command_from_path(&resolved, args, locale::LC_C);

    let result =
        tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output()).await;

    match result {
        Ok(Ok(output)) => {
            let code = output.status.code().unwrap_or(-1);
            if output.status.success() || allowed_codes.contains(&code) {
                Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                Err(AppError::Command(format!(
                    "'{bin}' exited with code {code}: {stderr}"
                )))
            }
        }
        Ok(Err(e)) => {
            let raw = e.to_string();
            if raw.contains(error_pattern::PROGRAM_NOT_FOUND)
                || raw.contains(error_pattern::FILE_NOT_FOUND)
                || raw.contains(error_pattern::NO_SUCH_FILE)
            {
                Err(AppError::BinaryNotFound(format!(
                    "'{bin}' not found in PATH or ~/.cargo/bin. Please install it first."
                )))
            } else if raw.contains(error_pattern::OS_ERROR_448)
                || raw.contains(error_pattern::OS_ERROR_448_SHORT)
            {
                Err(AppError::Command(format!(
                    "failed to execute '{bin}': Windows security blocked execution (os error 448 - untrusted mount point). \
                    This is usually caused by Windows Controlled Folder Access. Try adding the Rust toolchain \
                    directory (D:\\Rust) or this application to Windows Defender exclusions, or add the app to \
                    Controlled Folder Access allowed apps. Original error: {raw}"
                )))
            } else {
                Err(AppError::Command(format!(
                    "failed to execute '{bin}': {raw}"
                )))
            }
        }
        Err(elapsed) => Err(AppError::Timeout(format!(
            "command '{bin}' timed out after {timeout_secs}s: {elapsed}"
        ))),
    }
}

// ── Cancel-aware streaming variant ────────────────────────────────────────

impl CommandRunner for AppHandle {
    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout_secs: u64,
    ) -> BoxFuture<'a, AppResult<String>> {
        Box::pin(run_command(program, args, timeout_secs))
    }

    fn run_allow_codes<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout_secs: u64,
        allow_codes: &'a [i32],
    ) -> BoxFuture<'a, AppResult<String>> {
        Box::pin(run_command_with_timeout_allow_codes(
            program,
            args,
            timeout_secs,
            allow_codes,
        ))
    }

    fn run_with_cwd<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        cwd: &'a str,
        timeout_secs: u64,
    ) -> BoxFuture<'a, AppResult<String>> {
        Box::pin(run_command_with_cwd(program, args, cwd, timeout_secs))
    }

    fn run_no_timeout<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
    ) -> BoxFuture<'a, AppResult<String>> {
        Box::pin(run_command_no_timeout(program, args))
    }

    fn run_streaming<'a>(&'a self, req: StreamingRun<'a>) -> BoxFuture<'a, AppResult<()>> {
        Box::pin(run_command_with_cancel(
            self.clone(),
            req.program,
            req.args,
            req.locale_key,
            req.log_event,
            req.finished_event,
            req.timeout_secs,
            req.cancel,
        ))
    }

    fn run_streaming_retry<'a>(
        &'a self,
        req: StreamingRun<'a>,
        max_retries: u32,
        retry_delay_ms: u64,
    ) -> BoxFuture<'a, AppResult<()>> {
        Box::pin(run_command_with_cancel_retry(
            self.clone(),
            req.program,
            req.args,
            req.locale_key,
            req.log_event,
            req.finished_event,
            max_retries,
            retry_delay_ms,
            req.timeout_secs,
            req.cancel,
        ))
    }

    fn invalidate_mirror_env_cache(&self) {
        invalidate_mirror_env_cache();
    }
}

/// Like `run_command_with_streaming`, but awaits the cancellation signal and
/// kills the child process if cancellation is requested.
///
/// This variant is used by long-running background tasks (e.g., `install_rustup`)
/// that need to support user-initiated cancellation from the frontend.
///
/// Uses the [`CancelHandle`] signal for zero-latency event-driven cancellation
/// instead of polling every 500ms.
#[allow(clippy::too_many_arguments)]
pub async fn run_command_with_cancel(
    app: AppHandle,
    command: &str,
    args: &[&str],
    locale_key: &str,
    log_event: &str,
    finished_event: &str,
    timeout_secs: u64,
    cancel: &dyn CancelHandle,
) -> AppResult<()> {
    let resolved = resolve_binary(command);
    let mut child_cmd = init_command_from_path(&resolved, args, locale_key);

    let mut child = child_cmd.spawn().map_err(|e| {
        let raw = e.to_string();
        if raw.contains(error_pattern::PROGRAM_NOT_FOUND)
            || raw.contains(error_pattern::FILE_NOT_FOUND)
            || raw.contains(error_pattern::NO_SUCH_FILE)
        {
            AppError::BinaryNotFound(format!(
                "'{command}' not found in PATH or ~/.cargo/bin. Please install it first."
            ))
        } else {
            AppError::Command(format!("failed to spawn '{command}': {e}"))
        }
    })?;

    if let Some(stderr) = child.stderr.take() {
        spawn_line_reader(app.clone(), stderr, log_event.to_string());
    }
    if let Some(stdout) = child.stdout.take() {
        spawn_line_reader(app.clone(), stdout, log_event.to_string());
    }

    let cancel_fut = cancel.cancelled();
    let wait_fut = child.wait();
    let timeout_fut = tokio::time::sleep(std::time::Duration::from_secs(timeout_secs));

    tokio::select! {
        _ = cancel_fut => {
            let _ = child.kill().await;
            let _ = app.emit(finished_event, ());
            Err(AppError::Command("Task cancelled by user".to_string()))
        }

        status_result = wait_fut => {
            match status_result {
                Ok(status) => {
                    let _ = app.emit(finished_event, ());
                    if status.success() {
                        Ok(())
                    } else {
                        let code = status.code().unwrap_or(-1);
                        Err(AppError::Command(format!(
                            "command failed with exit code {code}"
                        )))
                    }
                }
                Err(e) => {
                    let _ = app.emit(finished_event, ());
                    Err(AppError::Command(format!(
                        "failed to wait for process: {e}"
                    )))
                }
            }
        }

        _ = timeout_fut => {
            let _ = child.kill().await;
            let _ = app.emit(finished_event, ());
            Err(AppError::Timeout(format!(
                "command '{command}' timed out after {timeout_secs}s"
            )))
        }
    }
}

/// Execute a command in a specific working directory.
///
/// Used by `rustup override set/unset` which need to run in the target directory.
///
/// If the command does not complete within `timeout_secs`, `AppError::Timeout` is returned.
pub async fn run_command_with_cwd(
    bin: &str,
    args: &[&str],
    cwd: &str,
    timeout_secs: u64,
) -> AppResult<String> {
    let resolved = resolve_binary(bin);
    let mut cmd = init_command_from_path(&resolved, args, locale::LC_C);
    cmd.current_dir(cwd);

    let result =
        tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output()).await;

    match result {
        Ok(Ok(output)) => {
            if output.status.success() {
                Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let code = output.status.code().unwrap_or(-1);
                Err(AppError::Command(format!(
                    "'{bin}' exited with code {code}: {stderr}"
                )))
            }
        }
        Ok(Err(e)) => {
            let raw = e.to_string();
            if raw.contains("program not found")
                || raw.contains("cannot find the file specified")
                || raw.contains("No such file or directory")
            {
                Err(AppError::BinaryNotFound(format!(
                    "'{bin}' not found in PATH or ~/.cargo/bin. Please install it first."
                )))
            } else {
                Err(AppError::Command(format!(
                    "failed to execute '{bin}' in '{cwd}': {e}"
                )))
            }
        }
        Err(elapsed) => Err(AppError::Timeout(format!(
            "command '{bin}' timed out after {timeout_secs}s: {elapsed}"
        ))),
    }
}

/// Like `run_command_with_cancel`, but with automatic retry on failure.
///
/// Checks `cancel_flag` (AtomicBool) between retry attempts for fast
/// cancellation, and passes `cancel_notify` (Notify) to the inner
/// `run_command_with_cancel` for zero-latency event-driven cancellation
/// during execution.
#[allow(clippy::too_many_arguments)]
pub async fn run_command_with_cancel_retry(
    app: AppHandle,
    command: &str,
    args: &[&str],
    locale_key: &str,
    log_event: &str,
    finished_event: &str,
    max_retries: u32,
    retry_delay_ms: u64,
    timeout_secs: u64,
    cancel: &dyn CancelHandle,
) -> AppResult<()> {
    let mut attempt: u32 = 0;

    loop {
        if cancel.is_cancelled() {
            return Err(AppError::Command("Task cancelled by user".to_string()));
        }

        attempt += 1;

        if attempt > 1 {
            let retry_msg = format!(
                "Retry attempt {attempt}/{total}...",
                attempt = attempt,
                total = max_retries + 1
            );
            let _ = app.emit(log_event, &retry_msg);
        }

        let result = run_command_with_cancel(
            app.clone(),
            command,
            args,
            locale_key,
            log_event,
            finished_event,
            timeout_secs,
            cancel,
        )
        .await;

        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                if cancel.is_cancelled() {
                    return Err(AppError::Command("Task cancelled by user".to_string()));
                }

                let remaining = (max_retries + 1).saturating_sub(attempt);
                if remaining == 0 {
                    return Err(e);
                }

                let delay = retry_delay_ms * 2u64.pow(attempt.saturating_sub(2));
                let capped_delay = delay.min(60_000);

                let error_msg = format!(
                    "Update failed on attempt {attempt}/{total}. Retrying in {delay}s...",
                    attempt = attempt,
                    total = max_retries + 1,
                    delay = capped_delay / 1000
                );
                let _ = app.emit(log_event, &error_msg);

                tokio::time::sleep(std::time::Duration::from_millis(capped_delay)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 跨平台执行一段 shell 脚本：Windows 用 `cmd /C`，类 Unix 用 `sh -c`。
    fn shell_args(script: &str) -> (&'static str, Vec<String>) {
        #[cfg(windows)]
        {
            ("cmd", vec!["/C".to_string(), script.to_string()])
        }
        #[cfg(not(windows))]
        {
            ("sh", vec!["-c".to_string(), script.to_string()])
        }
    }

    async fn run_shell(script: &str, timeout_secs: u64) -> AppResult<String> {
        let (bin, args) = shell_args(script);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run_command(bin, &arg_refs, timeout_secs).await
    }

    #[tokio::test]
    async fn test_run_command_success() {
        let result = run_shell("echo hello", 30).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "hello");
    }

    #[tokio::test]
    async fn test_run_command_not_found() {
        let result = run_command("nonexistent_binary_xyz_12345", &[], 30).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::BinaryNotFound(msg) => assert!(msg.contains("not found")),
            other => panic!("expected BinaryNotFound error, got: {other}"),
        }
    }

    #[tokio::test]
    async fn test_run_command_with_timeout_success() {
        let result = run_shell("echo fast", 5).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "fast");
    }

    #[tokio::test]
    async fn test_run_command_exit_nonzero() {
        let result = run_shell("exit 1", 30).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            AppError::Command(msg) => assert!(msg.contains("exited with code")),
            other => panic!("expected Command error, got: {other}"),
        }
    }
}
