//! Domain parsing services — pure functions for parsing CLI tool output.
//!
//! No framework dependencies, no I/O, no side effects.

use crate::domain::error::AppResult;
use crate::domain::toolchain::constants::{channel, system_binary};
use crate::domain::toolchain::entity::{
    CargoPluginInfo, ComponentInfo, CrmTestResult, MirrorInfo, MirrorLatency, OverrideInfo,
    SearchResult, TargetInfo, ToolchainInfo, UpdateInfo,
};

// ── Component ──

pub fn parse_component_list(output: &str, installed_marker: &str) -> Vec<ComponentInfo> {
    let mut components = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let installed = line.contains(installed_marker);
        let name = line.replace(installed_marker, "").trim().to_string();
        if !name.is_empty() {
            components.push(ComponentInfo { name, installed });
        }
    }
    components
}

// ── Target ──

pub fn parse_target_list(
    output: &str,
    installed_marker: &str,
    default_marker: &str,
) -> Vec<TargetInfo> {
    let mut targets = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let installed = line.contains(installed_marker);
        let name = line
            .replace(installed_marker, "")
            .replace(default_marker, "")
            .trim()
            .to_string();
        if !name.is_empty() {
            targets.push(TargetInfo { name, installed });
        }
    }
    targets
}

// ── Override ──

pub fn parse_override_list(output: &str, no_overrides_marker: &str) -> Vec<OverrideInfo> {
    let mut overrides = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() || line.contains(no_overrides_marker) {
            continue;
        }
        let parts: Vec<&str> = line.splitn(2, char::is_whitespace).collect();
        if parts.len() == 2 {
            overrides.push(OverrideInfo {
                path: parts[0].trim().to_string(),
                toolchain: parts[1].trim().to_string(),
            });
        }
    }
    overrides
}

// ── Plugin ──

fn is_official_plugin(crate_name: &str, official_names: &[String]) -> bool {
    official_names.iter().any(|n| n == crate_name)
}

pub fn parse_cargo_plugin_list(
    output: &str,
    cargo_prefix: &str,
    official_names: &[String],
) -> Vec<CargoPluginInfo> {
    let mut plugins = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if !line.ends_with(':') {
            continue;
        }
        let line = &line[..line.len() - 1];
        let parts: Vec<&str> = line.splitn(2, ' ').collect();
        if parts.len() != 2 {
            continue;
        }
        let crate_name = parts[0].to_string();
        let version = parts[1].trim_start_matches('v').to_string();
        let name = crate_name
            .strip_prefix(cargo_prefix)
            .unwrap_or(&crate_name)
            .to_string();
        plugins.push(CargoPluginInfo {
            name,
            crate_name: crate_name.clone(),
            version,
            is_official: is_official_plugin(&crate_name, official_names),
            update_available: false,
        });
    }
    plugins
}

pub fn parse_search_results(output: &str) -> Vec<SearchResult> {
    let mut results = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((name_ver, desc_part)) = line.split_once('#') else {
            continue;
        };
        let description = desc_part.trim().to_string();
        let Some((name, ver)) = name_ver.trim().split_once(" = ") else {
            continue;
        };
        results.push(SearchResult {
            name: name.trim().to_string(),
            description,
            version: ver.trim().trim_matches('"').to_string(),
        });
    }
    results
}

// ── Mirror ──

pub fn parse_mirror_list(output: &str) -> Vec<MirrorInfo> {
    let mut mirrors = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (is_current, line) = if let Some(rest) = line.strip_prefix('*') {
            (true, rest.trim())
        } else {
            (false, line)
        };
        let Some((name_part, index_part)) = line.split_once(" - ") else {
            continue;
        };
        let name = name_part.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let index_raw = index_part.trim().trim_matches('`').to_string();
        let mirror_type = if index_raw.starts_with("sparse+") {
            "sparse".to_string()
        } else if index_raw.ends_with(".git") {
            "git".to_string()
        } else {
            "other".to_string()
        };
        mirrors.push(MirrorInfo {
            name,
            index: index_raw,
            mirror_type,
            is_current,
        });
    }
    mirrors
}

pub fn parse_test_results(output: &str) -> CrmTestResult {
    let mut latencies: Vec<MirrorLatency> = Vec::new();
    let mut current_section = "";
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.contains("网络连接延迟") || line.contains("Network latency") {
            current_section = "network";
            continue;
        }
        if line.contains("软件包下载延迟") || line.contains("Download latency") {
            current_section = "download";
            continue;
        }
        let (is_current, line) = if let Some(rest) = line.strip_prefix('*') {
            (true, rest.trim())
        } else {
            (false, line)
        };
        let Some((name_part, value_part)) = line.split_once("--") else {
            continue;
        };
        let name = name_part.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let value_part = value_part.trim();
        let entry = latencies.iter_mut().find(|l| l.name == name);
        let entry = if let Some(e) = entry {
            e
        } else {
            latencies.push(MirrorLatency {
                name: name.clone(),
                is_current,
                network_ms: None,
                download_ms: None,
            });
            // 刚刚 push，last_mut 必然 Some；防御性降级为跳过该行（逻辑上不可达）
            match latencies.last_mut() {
                Some(e) => e,
                None => continue,
            }
        };
        if is_current {
            entry.is_current = true;
        }
        if value_part != "failed" {
            let ms: Option<u64> = value_part
                .split_whitespace()
                .next()
                .and_then(|s| s.parse().ok());
            match current_section {
                "network" => entry.network_ms = ms,
                "download" => entry.download_ms = ms,
                _ => entry.network_ms = ms,
            }
        }
    }
    CrmTestResult { latencies }
}

// ── Toolchain ──

/// Check if a toolchain name contains a date pattern like `YYYY-MM-DD`.
///
/// Examples:
/// - `stable-2026-03-26-x86_64-pc-windows-msvc` → true
/// - `nightly-2025-01-15-x86_64-pc-windows-msvc` → true
/// - `stable-x86_64-pc-windows-msvc` → false
/// - `1.75.0-x86_64-pc-windows-msvc` → false
pub fn toolchain_name_has_date(name: &str) -> bool {
    let parts: Vec<&str> = name.split('-').collect();
    if parts.len() < 4 {
        return false;
    }
    let year = parts[1].parse::<u32>().unwrap_or(0);
    let month = parts[2].parse::<u32>().unwrap_or(0);
    let day = parts[3].parse::<u32>().unwrap_or(0);
    (2000..=2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Build a display name by replacing the date portion with the given version string.
///
/// Examples:
/// - (`stable-2026-03-26-x86_64-pc-windows-msvc`, `1.95.0`) → `stable-1.95.0-x86_64-pc-windows-msvc`
/// - (`nightly-2025-01-15-aarch64-apple-darwin`, `1.89.0`) → `nightly-1.89.0-aarch64-apple-darwin`
/// - (`stable-x86_64-pc-windows-msvc`, `1.95.0`) → `stable-1.95.0-x86_64-pc-windows-msvc`
/// - (`1.95.0-x86_64-pc-windows-msvc`, `1.95.0`) → `1.95.0-x86_64-pc-windows-msvc` (unchanged)
pub fn build_display_name(name: &str, version: &str) -> String {
    let parts: Vec<&str> = name.split('-').collect();
    if parts.len() >= 4 && toolchain_name_has_date(name) {
        let mut display_parts: Vec<&str> = vec![parts[0]];
        display_parts.push(version);
        display_parts.extend_from_slice(&parts[4..]);
        display_parts.join("-")
    } else if parts.len() >= 2
        && matches!(parts[0], channel::STABLE | channel::BETA | channel::NIGHTLY)
        && !toolchain_name_has_date(name)
    {
        let mut display_parts: Vec<&str> = vec![parts[0]];
        display_parts.push(version);
        display_parts.extend_from_slice(&parts[1..]);
        display_parts.join("-")
    } else {
        name.to_string()
    }
}

/// Parse the rustc version from `rustc --version` output.
///
/// Input: `rustc 1.95.0 (2f993c6a6 2026-03-26)`
/// Output: `1.95.0`
pub fn parse_rustc_version(output: &str) -> Option<String> {
    let line = output.lines().next()?.trim();
    let after_rustc = line.strip_prefix("rustc ")?;
    let version = after_rustc.split_whitespace().next()?;
    if version
        .split('.')
        .any(|p| p.parse::<u32>().is_err() && !p.starts_with(|c: char| c.is_ascii_digit()))
    {
        if version.split('.').next()?.parse::<u32>().is_ok() {
            return Some(version.to_string());
        }
        return None;
    }
    Some(version.to_string())
}

/// Parse `rustup show` output to extract toolchain→version mappings.
///
/// Scans the "installed toolchains" section of `rustup show` output.  
/// Each toolchain entry is a toolchain name line followed by a `rustc <version>` line:
///
/// ```text
/// stable-x86_64-pc-windows-msvc (default)
/// rustc 1.85.0 (4d91de4e4 2025-02-17)
/// nightly-x86_64-pc-windows-msvc
/// rustc 1.87.0-nightly (3a4b44391 2025-01-19)
/// ```
///
/// Returns a map of `toolchain_name → rustc_version`.
pub fn parse_rustup_show_versions(output: &str) -> std::collections::HashMap<String, String> {
    let mut versions = std::collections::HashMap::new();
    let mut in_installed_section = false;
    let mut pending_toolchain: Option<String> = None;

    for line in output.lines() {
        let line = line.trim();

        if line == "installed toolchains" {
            in_installed_section = true;
            continue;
        }
        if in_installed_section
            && (line.starts_with("active toolchain") || line.starts_with("----"))
        {
            // Still in header or separator — skip
            continue;
        }
        if in_installed_section
            && line.starts_with("active")
            && !line.starts_with("active toolchain")
        {
            // "active toolchain" section started — stop collecting
            in_installed_section = false;
            continue;
        }

        if !in_installed_section {
            continue;
        }

        if let Some(version) = line.strip_prefix("rustc ") {
            if let Some(tc_name) = pending_toolchain.take()
                && let Some(ver) = parse_rustc_version(&format!("rustc {version}"))
            {
                versions.insert(tc_name, ver);
            }
        } else if !line.is_empty() {
            // Looks like a toolchain name line — strip markers
            let name = line.split('(').next().unwrap_or(line).trim().to_string();
            if !name.is_empty() && name.chars().any(|c| c == '-') {
                pending_toolchain = Some(name);
            }
        }
    }

    versions
}

pub fn parse_channel_from_name(name: &str) -> String {
    let parts: Vec<&str> = name.split('-').collect();
    if parts.is_empty() {
        return name.to_string();
    }
    match parts[0] {
        channel::STABLE | channel::BETA | channel::NIGHTLY => return parts[0].to_string(),
        _ => {}
    }
    if parts[0].parse::<f64>().is_ok() {
        return parts[0].to_string();
    }
    parts[0].to_string()
}

pub fn parse_toolchain_list(
    output: &str,
    default_marker: &str,
    active_marker: &str,
) -> AppResult<Vec<ToolchainInfo>> {
    let mut toolchains = Vec::new();
    let default_text = default_marker.trim_matches(|c| c == '(' || c == ')');
    let active_text = active_marker.trim_matches(|c| c == '(' || c == ')');
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let is_default = line.contains(default_marker)
            || line.contains(&format!("(active, {default_text})"))
            || line.contains(&format!("({active_text}, {default_text})"));
        let is_active = line.contains(active_marker) && !is_default;
        let name = line.split('(').next().unwrap_or("").trim().to_string();
        if name.is_empty() {
            continue;
        }
        let channel_name = parse_channel_from_name(&name);
        toolchains.push(ToolchainInfo {
            name: name.clone(),
            display_name: name,
            channel: channel_name,
            is_default,
            is_active,
        });
    }
    Ok(toolchains)
}

// ── Update ──

pub fn is_valid_toolchain_name(name: &str) -> bool {
    if name == "rustup" {
        return true;
    }
    let parts: Vec<&str> = name.splitn(2, '-').collect();
    if parts.len() != 2 {
        return false;
    }
    let ch = parts[0];
    let rest = parts[1];
    let valid_channel = matches!(ch, channel::STABLE | channel::BETA | channel::NIGHTLY)
        || ch.chars().next().is_some_and(|c| c.is_ascii_digit());
    let has_target_triple = rest.split('-').count() >= 3;
    valid_channel && has_target_triple
}

pub fn parse_check_update(
    output: &str,
    status_separator: &str,
    up_to_date_marker: &str,
    update_available_marker: &str,
    version_separator: &str,
) -> Vec<UpdateInfo> {
    let mut updates = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.splitn(2, status_separator).collect();
        if parts.len() != 2 {
            continue;
        }
        let toolchain = parts[0].trim().to_string();
        let status = parts[1].trim();
        if !is_valid_toolchain_name(&toolchain) {
            continue;
        }
        let (up_to_date, new_version, current_version) = if status.starts_with(up_to_date_marker) {
            let ver = status.split(": ").nth(1).map(|v| v.trim().to_string());
            (true, None, ver)
        } else if status.starts_with(update_available_marker) {
            let after_colon = status.split(": ").nth(1).unwrap_or("").trim();
            let version_parts: Vec<&str> = after_colon.split(version_separator).collect();
            let cur = version_parts.first().map(|v| v.trim().to_string());
            let new = version_parts.get(1).map(|v| v.trim().to_string());
            (false, new, cur)
        } else {
            continue;
        };
        updates.push(UpdateInfo {
            toolchain,
            up_to_date,
            new_version,
            current_version,
        });
    }
    updates
}

/// Validate that a binary name/path is a known Rust toolchain binary.
///
/// This prevents arbitrary command execution by rejecting unexpected
/// binary names passed from the frontend. Only `rustup` and `cargo`
/// (with or without `.exe` suffix and absolute path) are allowed.
pub fn validate_rust_binary(name: &str) -> Result<(), String> {
    // Extract the file stem (e.g. "rustup" from "C:\Users\...\.cargo\bin\rustup.exe")
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);

    match stem {
        system_binary::RUSTUP | system_binary::CARGO => Ok(()),
        other => Err(format!(
            "invalid binary name '{other}': only '{}' and '{}' are allowed",
            system_binary::RUSTUP,
            system_binary::CARGO
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_display_name_date_format() {
        let result = build_display_name("stable-2026-03-26-x86_64-pc-windows-msvc", "1.95.0");
        assert_eq!(result, "stable-1.95.0-x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_build_display_name_channel_only() {
        let result = build_display_name("stable-x86_64-pc-windows-msvc", "1.95.0");
        assert_eq!(result, "stable-1.95.0-x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_build_display_name_nightly_no_date() {
        let result = build_display_name("nightly-x86_64-pc-windows-msvc", "1.96.0");
        assert_eq!(result, "nightly-1.96.0-x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_build_display_name_version_format_unchanged() {
        let result = build_display_name("1.95.0-x86_64-pc-windows-msvc", "1.95.0");
        assert_eq!(result, "1.95.0-x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_build_display_name_beta_channel_only() {
        let result = build_display_name("beta-x86_64-pc-windows-msvc", "1.96.0");
        assert_eq!(result, "beta-1.96.0-x86_64-pc-windows-msvc");
    }

    #[test]
    fn test_parse_search_results_valid_line() {
        let output = "serde_json = \"1.0.215\" # A JSON serialization framework\n";
        let results = parse_search_results(output);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "serde_json");
        assert_eq!(results[0].version, "1.0.215");
        assert_eq!(results[0].description, "A JSON serialization framework");
    }

    #[test]
    fn test_parse_search_results_skips_malformed_lines() {
        // 空行 / 无 '#' 分隔 / 无 " = " 分隔的行都应被跳过
        let output = "\nserde_json = \"1.0.215\"\nserde_json 1.0.215 # missing equals\n";
        let results = parse_search_results(output);
        assert!(results.is_empty());
    }

    #[test]
    fn test_toolchain_name_has_date_detects_date_pattern() {
        assert!(toolchain_name_has_date(
            "stable-2026-03-26-x86_64-pc-windows-msvc"
        ));
        assert!(toolchain_name_has_date(
            "nightly-2025-01-15-aarch64-apple-darwin"
        ));
        // 恰好 4 段的边界输入
        assert!(toolchain_name_has_date("stable-2026-03-26"));
    }

    #[test]
    fn test_toolchain_name_has_date_rejects_invalid_parts() {
        assert!(!toolchain_name_has_date("stable"));
        assert!(!toolchain_name_has_date("stable-x86_64-pc-windows-msvc"));
        assert!(!toolchain_name_has_date(
            "stable-2026-13-01-x86_64-pc-windows-msvc"
        ));
        assert!(!toolchain_name_has_date(
            "stable-1999-01-01-x86_64-pc-windows-msvc"
        ));
        assert!(!toolchain_name_has_date("1.75.0-x86_64-pc-windows-msvc"));
    }

    #[test]
    fn test_parse_rustc_version_extracts_version() {
        assert_eq!(
            parse_rustc_version("rustc 1.95.0 (2f993c6a6 2026-03-26)"),
            Some("1.95.0".to_string())
        );
        assert_eq!(
            parse_rustc_version("rustc 1.87.0-nightly (3a4b44391 2025-01-19)"),
            Some("1.87.0-nightly".to_string())
        );
    }

    #[test]
    fn test_parse_rustc_version_rejects_non_rustc_output() {
        assert_eq!(parse_rustc_version(""), None);
        assert_eq!(
            parse_rustc_version("cargo 1.95.0 (2f993c6a6 2026-03-26)"),
            None
        );
        assert_eq!(
            parse_rustc_version("rustc nightly-1.95.0 (abc 2026-01-01)"),
            None
        );
    }

    #[test]
    fn test_parse_rustup_show_versions_parses_installed_section() {
        let output = concat!(
            "installed toolchains\n",
            "--------------------\n",
            "\n",
            "stable-x86_64-pc-windows-msvc (default)\n",
            "rustc 1.85.0 (4d91de4e4 2025-02-17)\n",
            "\n",
            "nightly-2025-01-15-x86_64-pc-windows-msvc\n",
            "rustc 1.87.0-nightly (3a4b44391 2025-01-19)\n",
            "\n",
            "active toolchain\n",
            "--------------------\n",
            "\n",
            "stable-x86_64-pc-windows-msvc (default)\n",
            "rustc 1.85.0 (4d91de4e4 2025-02-17)"
        );
        let versions = parse_rustup_show_versions(output);
        assert_eq!(versions.len(), 2);
        assert_eq!(
            versions
                .get("stable-x86_64-pc-windows-msvc")
                .map(String::as_str),
            Some("1.85.0")
        );
        assert_eq!(
            versions
                .get("nightly-2025-01-15-x86_64-pc-windows-msvc")
                .map(String::as_str),
            Some("1.87.0-nightly")
        );
    }

    #[test]
    fn test_parse_rustup_show_versions_stops_at_active_marker_line() {
        // 以 "active" 开头但不是 "active toolchain" 的行触发停止采集分支
        let output = concat!(
            "installed toolchains\n",
            "--------------------\n",
            "stable-x86_64-pc-windows-msvc (default)\n",
            "rustc 1.85.0 (4d91de4e4 2025-02-17)\n",
            "active nightly-x86_64-pc-windows-msvc\n",
            "rustc 1.96.0-nightly (aaa 2026-01-01)"
        );
        let versions = parse_rustup_show_versions(output);
        assert_eq!(versions.len(), 1);
        assert!(versions.contains_key("stable-x86_64-pc-windows-msvc"));
        assert!(!versions.contains_key("nightly-x86_64-pc-windows-msvc"));
    }

    #[test]
    fn test_parse_rustup_show_versions_ignores_output_outside_section() {
        let output = concat!(
            "rustc 1.95.0 (2f993c6a6 2026-03-26)\n",
            "stable-x86_64-pc-windows-msvc"
        );
        let versions = parse_rustup_show_versions(output);
        assert!(versions.is_empty());
    }

    #[test]
    fn test_parse_channel_from_name_extracts_prefix() {
        assert_eq!(
            parse_channel_from_name("stable-x86_64-pc-windows-msvc"),
            "stable"
        );
        assert_eq!(
            parse_channel_from_name("1.75.0-x86_64-pc-windows-msvc"),
            "1.75.0"
        );
    }

    #[test]
    fn test_is_valid_toolchain_name_accepts_known_names() {
        assert!(is_valid_toolchain_name("rustup"));
        assert!(is_valid_toolchain_name("stable-x86_64-pc-windows-msvc"));
        assert!(is_valid_toolchain_name("1.75.0-x86_64-pc-windows-msvc"));
        assert!(is_valid_toolchain_name("nightly-aarch64-apple-darwin"));
    }

    #[test]
    fn test_is_valid_toolchain_name_rejects_unknown_names() {
        assert!(!is_valid_toolchain_name("nightly"));
        assert!(!is_valid_toolchain_name("custom-toolchain"));
        assert!(!is_valid_toolchain_name("stable-pc"));
    }

    #[test]
    fn test_validate_rust_binary_accepts_allowed_binaries() {
        assert!(validate_rust_binary("rustup").is_ok());
        assert!(validate_rust_binary("cargo").is_ok());
        assert!(validate_rust_binary("cargo.exe").is_ok());
        assert!(validate_rust_binary("C:/Users/dev/.cargo/bin/rustup.exe").is_ok());
        assert!(validate_rust_binary("/home/dev/.cargo/bin/cargo").is_ok());
    }

    #[test]
    fn test_validate_rust_binary_rejects_other_binaries() {
        let err = validate_rust_binary("sh").unwrap_err();
        assert!(err.contains("invalid binary name 'sh'"));
        assert!(err.contains("only 'rustup' and 'cargo' are allowed"));
        assert!(validate_rust_binary("cmd.exe").is_err());
        assert!(validate_rust_binary("C:/Windows/System32/powershell.exe").is_err());
    }

    #[test]
    fn test_parse_test_results_first_line_creates_entry() {
        // 覆盖 B1 降级路径的 Some 分支：新镜像行 push 之后 last_mut 必为 Some。
        // None 分支逻辑上不可达（push 保证 Vec 非空），不存在能触发它的输入，
        // 此处以首行新建镜像条目的路径覆盖其周边边界。
        let result = parse_test_results("tuna -- 88 ms");
        assert_eq!(result.latencies.len(), 1);
        assert_eq!(result.latencies[0].name, "tuna");
        assert_eq!(result.latencies[0].network_ms, Some(88));
        assert!(!result.latencies[0].is_current);
    }

    #[test]
    fn test_parse_test_results_lines_before_section_go_to_network() {
        // 尚未出现任何分区标题时，数值走默认（network）分支
        let output = "tuna -- 120 ms\n网络连接延迟:\nbfsu -- 96 ms";
        let result = parse_test_results(output);
        let tuna = result.latencies.iter().find(|l| l.name == "tuna").unwrap();
        assert_eq!(tuna.network_ms, Some(120));
        let bfsu = result.latencies.iter().find(|l| l.name == "bfsu").unwrap();
        assert_eq!(bfsu.network_ms, Some(96));
    }

    #[test]
    fn test_parse_test_results_non_numeric_value_overwrites_with_none() {
        // 同一镜像第二次出现且数值畸形时，解析失败降级为 None（覆盖已有的 Some）
        let output = "网络连接延迟:\nbfsu -- 96 ms\nbfsu -- abc ms";
        let result = parse_test_results(output);
        assert_eq!(result.latencies.len(), 1);
        assert_eq!(result.latencies[0].network_ms, None);
    }

    #[test]
    fn test_parse_component_list_skips_marker_only_line() {
        let output = "(installed)\nclippy (installed)\nrustfmt";
        let components = parse_component_list(output, "(installed)");
        assert_eq!(components.len(), 2);
        assert_eq!(components[0].name, "clippy");
        assert!(components[0].installed);
        assert_eq!(components[1].name, "rustfmt");
        assert!(!components[1].installed);
    }

    #[test]
    fn test_parse_target_list_skips_marker_only_line() {
        let output = "(default)\nwasm32-unknown-unknown (installed)";
        let targets = parse_target_list(output, "(installed)", "(default)");
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, "wasm32-unknown-unknown");
        assert!(targets[0].installed);
    }

    #[test]
    fn test_parse_mirror_list_skips_lines_without_separator() {
        let output =
            "no separator here\n\nrsproxy - `https://rsproxy.cn/crates.io-index`\ngarbage line";
        let mirrors = parse_mirror_list(output);
        assert_eq!(mirrors.len(), 1);
        assert_eq!(mirrors[0].name, "rsproxy");
    }
}
