//! Unix implementation using shell config files.

use crate::domain::error::{AppError, AppResult};

#[cfg(not(windows))]
const RUSTVERSE_MARKER: &str = "# RustVerse managed";

#[cfg(not(windows))]
pub(super) fn persist_env_var_unix(name: &str, value: &str) -> AppResult<()> {
    let shell_config = find_shell_config()?;
    let content = std::fs::read_to_string(&shell_config).unwrap_or_default();
    let filtered = remove_managed_lines(&content, name);
    let export_line = format!("export {name}={value}  {RUSTVERSE_MARKER}");
    let mut new_content = if filtered.is_empty() {
        export_line
    } else if filtered.ends_with('\n') {
        format!("{filtered}{export_line}\n")
    } else {
        format!("{filtered}\n{export_line}\n")
    };
    if name == "CARGO_HOME" {
        let path_line = format!(r#"export PATH="$CARGO_HOME/bin:$PATH"  {RUSTVERSE_MARKER}_PATH"#);
        let without_path = remove_managed_path_lines(&new_content);
        new_content = if without_path.ends_with('\n') {
            format!("{without_path}{path_line}\n")
        } else {
            format!("{without_path}\n{path_line}\n")
        };
    }
    std::fs::write(&shell_config, new_content)
        .map_err(|e| AppError::Config(format!("failed to write shell config: {e}")))?;
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn remove_persisted_env_var_unix(name: &str) -> AppResult<()> {
    let shell_config = find_shell_config()?;
    let content = std::fs::read_to_string(&shell_config).unwrap_or_default();
    let mut filtered = remove_managed_lines(&content, name);
    if name == "CARGO_HOME" {
        filtered = remove_managed_path_lines(&filtered);
    }
    std::fs::write(&shell_config, filtered)
        .map_err(|e| AppError::Config(format!("failed to write shell config: {e}")))?;
    Ok(())
}

#[cfg(not(windows))]
pub(super) fn is_env_var_persisted_unix(name: &str) -> AppResult<bool> {
    let shell_config = match find_shell_config() {
        Ok(p) => p,
        Err(_) => return Ok(false),
    };
    let content = std::fs::read_to_string(&shell_config).unwrap_or_default();
    Ok(content
        .lines()
        .any(|line| line.contains(RUSTVERSE_MARKER) && line.contains(&format!("export {name}="))))
}

#[cfg(not(windows))]
pub(super) fn list_persisted_env_vars_unix() -> AppResult<Vec<String>> {
    let shell_config = match find_shell_config() {
        Ok(p) => p,
        Err(_) => return Ok(Vec::new()),
    };
    let content = std::fs::read_to_string(&shell_config).unwrap_or_default();
    let mut result = Vec::new();
    for line in content.lines() {
        if line.contains(RUSTVERSE_MARKER) {
            if let Some(name) = line.strip_prefix("export ") {
                if let Some(name) = name.split('=').next() {
                    result.push(name.trim().to_string());
                }
            }
        }
    }
    Ok(result)
}

#[cfg(not(windows))]
fn find_shell_config() -> AppResult<std::path::PathBuf> {
    let home = dirs::home_dir()
        .ok_or_else(|| AppError::Config("cannot determine home directory".to_string()))?;
    let shell = std::env::var("SHELL").unwrap_or_default();
    let config_file = if shell.contains("zsh") {
        home.join(".zshrc")
    } else if shell.contains("bash") {
        let bashrc = home.join(".bashrc");
        if bashrc.exists() {
            bashrc
        } else {
            home.join(".bash_profile")
        }
    } else {
        home.join(".profile")
    };
    if !config_file.exists() {
        std::fs::write(&config_file, "")
            .map_err(|e| AppError::Config(format!("failed to create shell config: {e}")))?;
    }
    Ok(config_file)
}

#[cfg(not(windows))]
fn remove_managed_lines(content: &str, var_name: &str) -> String {
    content
        .lines()
        .filter(|line| {
            !(line.contains(RUSTVERSE_MARKER) && line.contains(&format!("export {var_name}=")))
        })
        .collect::<Vec<&str>>()
        .join("\n")
}

#[cfg(not(windows))]
fn remove_managed_path_lines(content: &str) -> String {
    content
        .lines()
        .filter(|line| {
            !(line.contains(&format!("{RUSTVERSE_MARKER}_PATH")) && line.contains("CARGO_HOME/bin"))
        })
        .collect::<Vec<&str>>()
        .join("\n")
}
