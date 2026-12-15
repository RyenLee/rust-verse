use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::domain::toolchain::constants::{locale, log_module};

use super::mirror_env::inject_rustup_mirror_env;

/// Resolve a binary name to an absolute path.
///
/// Delegates to `find_binary` which searches:
/// 1. Current process PATH (`which::which`)
/// 2. System-level PATH from Windows Registry
/// 3. `CARGO_HOME/bin`
/// 4. `~/.cargo/bin`
///
/// Falls back to the original name if all lookups fail, so `Command::new`
/// can produce a clear error message.
pub(super) fn resolve_binary(bin: &str) -> std::path::PathBuf {
    if std::path::Path::new(bin).is_absolute() || bin.contains(std::path::MAIN_SEPARATOR) {
        return std::path::PathBuf::from(bin);
    }

    match crate::infrastructure::system::env::find_binary(bin) {
        Ok(path) => path,
        Err(_) => std::path::PathBuf::from(bin),
    }
}

/// Build a `tokio::process::Command` from a resolved absolute path.
///
/// Use this when the binary path has already been resolved by `resolve_binary`.
/// Does NOT call `resolve_binary` again.
pub(super) fn init_command_from_path(
    path: &std::path::Path,
    args: &[&str],
    locale: &str,
) -> Command {
    let mut cmd = Command::new(path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env(locale::LC_ALL, locale);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let proxy_config = crate::infrastructure::proxy::get_proxy_config();
    crate::infrastructure::proxy::apply_proxy_env(&mut cmd, &proxy_config);
    inject_rustup_mirror_env(&mut cmd);

    cmd
}

/// Read lines from a child process output stream and emit them as Tauri events.
/// Also writes each line to the log file for persistent logging.
pub(super) fn spawn_line_reader(
    app: AppHandle,
    stream: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    event_name: String,
) {
    let reader = BufReader::new(stream);
    let mut lines = reader.lines();
    tokio::spawn(async move {
        while let Ok(Some(line)) = lines.next_line().await {
            let _ = app.emit(&event_name, &line);
            crate::infrastructure::logger::logger()
                .info(log_module::STREAM, &format!("[{}] {}", event_name, line));
        }
    });
}
