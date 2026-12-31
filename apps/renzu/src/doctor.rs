//! Local prerequisite preflight for `renzu doctor`.
//!
//! Checks the resolved configuration, Docker and Compose availability, the
//! loopback ports published by `compose.yaml`, and writability of the reports
//! directory. Checks stay in plain functions where practical so tests do not
//! need Docker or fixed ports. External tools are invoked with fixed argument
//! arrays; no shell is used.

use crate::config::{Config, CONFIG_SCHEMA_VERSION};
use crate::CliError;
use serde::Serialize;
use std::fs::OpenOptions;
use std::io;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, ExitCode};

/// Current schema version for `renzu doctor --json` output envelopes.
///
/// This is separate from the report, CLI output, and config schemas. It changes
/// only by maintainer decision.
pub const DOCTOR_OUTPUT_SCHEMA_VERSION: u32 = 1;

/// Loopback ports published by the base `compose.yaml`.
///
/// Host port `5432` is opt-in through `compose.local.yaml` and is not required
/// for the documented base workflow.
pub const REQUIRED_PORTS: &[u16] = &[
    3000, 3100, 3200, 4317, 4318, 4319, 8080, 8081, 9090, 9464, 13133,
];

/// Extract a dotted version string (for example `27.0.0` or `v2.27.0`) from
/// command output such as `docker --version` or `docker compose version`.
///
/// Returns `"unknown"` when no version token can be parsed.
pub(crate) fn parse_command_version(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    for token in text.split_whitespace() {
        let cleaned: String = token
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.' || *c == 'v')
            .collect();
        let trimmed = cleaned.trim_start_matches('v');
        if !trimmed.is_empty()
            && trimmed
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(char::is_numeric))
        {
            return format!("v{trimmed}");
        }
    }
    "unknown".to_string()
}

/// Outcome of a single doctor check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    /// The prerequisite is present or usable.
    Ok,
    /// The prerequisite is missing or unusable; `fix` explains what to do.
    Fail,
    /// The check does not apply to the resolved target.
    Skip,
}

/// Result of one doctor check.
#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    /// Stable check name, used as a key in text and JSON output.
    pub name: String,
    /// Check outcome.
    pub status: CheckStatus,
    /// What was observed.
    pub detail: String,
    /// Concrete remediation for a failed check, if any.
    pub fix: Option<String>,
}

/// Versioned JSON envelope for `renzu doctor --json`.
#[derive(Debug, Serialize)]
pub struct DoctorOutput {
    /// Doctor output schema version for this envelope.
    pub schema_version: u32,
    /// Resolved configuration target.
    pub target: String,
    /// `true` only when no required check failed.
    pub ok: bool,
    /// Check results in stable order.
    pub checks: Vec<CheckResult>,
}

impl CheckResult {
    fn ok(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: CheckStatus::Ok,
            detail: detail.into(),
            fix: None,
        }
    }

    fn fail(name: impl Into<String>, detail: impl Into<String>, fix: &str) -> Self {
        Self {
            name: name.into(),
            status: CheckStatus::Fail,
            detail: detail.into(),
            fix: Some(fix.to_string()),
        }
    }

    fn skip(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: CheckStatus::Skip,
            detail: detail.into(),
            fix: None,
        }
    }
}

/// Render doctor output as deterministic human-readable text.
///
/// Labels and their order are part of the v1 output contract.
pub fn render_doctor_text(output: &DoctorOutput) -> String {
    let mut text = format!("renzu doctor (target: {})\n", output.target);
    for check in &output.checks {
        let label = match check.status {
            CheckStatus::Ok => "ok",
            CheckStatus::Fail => "fail",
            CheckStatus::Skip => "skip",
        };
        text.push_str(&format!("[{label}] {}: {}\n", check.name, check.detail));
        if let Some(fix) = &check.fix {
            text.push_str(&format!("  fix: {fix}\n"));
        }
    }
    text
}

/// Run the doctor preflight and print text or a versioned JSON envelope.
///
/// Exits 0 when no required check failed, 1 when a prerequisite failed. Config
/// errors are handled before this handler and exit 2 without stdout output.
pub fn doctor_command(config: &Config, json: bool) -> Result<ExitCode, CliError> {
    let checks = run_checks(config);
    let ok = checks.iter().all(|check| check.status != CheckStatus::Fail);
    let output = DoctorOutput {
        schema_version: DOCTOR_OUTPUT_SCHEMA_VERSION,
        target: config.target.clone(),
        ok,
        checks,
    };

    if json {
        let json = serde_json::to_string_pretty(&output)
            .map_err(|err| CliError::Internal(format!("serialize doctor output: {err}")))?;
        println!("{json}");
    } else {
        print!("{}", render_doctor_text(&output));
    }

    Ok(if ok {
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    })
}

fn run_checks(config: &Config) -> Vec<CheckResult> {
    let mut checks = vec![check_config(config), check_config_keys(config)];
    if config.target == "local" {
        checks.push(check_docker_cli());
        checks.push(check_compose());
        checks.push(check_docker_daemon());
        checks.extend(REQUIRED_PORTS.iter().copied().map(check_port));
    } else {
        checks.push(CheckResult::skip(
            "local prerequisites",
            format!(
                "target '{}' is not local; Docker, Compose, and port checks are skipped",
                config.target
            ),
        ));
    }
    checks.push(check_reports_dir(&config.reports_dir));
    checks.push(check_reports_dir_deep(&config.reports_dir));
    checks
}

fn check_config(config: &Config) -> CheckResult {
    CheckResult::ok(
        "config",
        format!(
            "valid (schema version {CONFIG_SCHEMA_VERSION}, target {})",
            config.target
        ),
    )
}

/// Report significant optional config keys that are unset, so an operator can
/// see what is running on defaults. This is advisory: unset optional keys use
/// documented defaults and do not fail doctor.
fn check_config_keys(config: &Config) -> CheckResult {
    let mut missing = Vec::new();
    if config.fault_api_token.is_none() {
        missing.push("fault_api_token (RENZU_FAULT_API_TOKEN)");
    }
    if config.grafana_user.is_none() {
        missing.push("grafana_user (RENZU_GRAFANA_USER)");
    }
    if config.grafana_password.is_none() {
        missing.push("grafana_password (RENZU_GRAFANA_PASSWORD)");
    }
    if missing.is_empty() {
        return CheckResult::ok("config keys", "all significant optional keys configured");
    }
    CheckResult::skip(
        "config keys",
        format!(
            "optional keys unset (using defaults): {}",
            missing.join(", ")
        ),
    )
}

fn check_docker_cli() -> CheckResult {
    const FIX: &str = "install Docker Engine with Compose V2, then re-run doctor";
    match Command::new("docker").arg("--version").output() {
        Ok(output) if output.status.success() => {
            let version = parse_command_version(&output.stdout);
            CheckResult::ok("docker", format!("CLI available ({version})"))
        }
        Ok(_) => CheckResult::fail("docker", "docker --version exited unsuccessfully", FIX),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            CheckResult::fail("docker", "docker CLI not found", FIX)
        }
        Err(err) => CheckResult::fail(
            "docker",
            format!("could not run docker --version: {err}"),
            FIX,
        ),
    }
}

fn check_compose() -> CheckResult {
    const FIX: &str = "install the Docker Compose V2 plugin, then re-run doctor";
    match Command::new("docker").args(["compose", "version"]).output() {
        Ok(output) if output.status.success() => {
            let version = parse_command_version(&output.stdout);
            CheckResult::ok("compose", format!("Compose V2 available ({version})"))
        }
        Ok(_) => CheckResult::fail(
            "compose",
            "docker compose version exited unsuccessfully",
            FIX,
        ),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            CheckResult::fail("compose", "docker CLI not found", FIX)
        }
        Err(err) => CheckResult::fail(
            "compose",
            format!("could not run docker compose version: {err}"),
            FIX,
        ),
    }
}

fn check_docker_daemon() -> CheckResult {
    const FIX: &str = "start the Docker daemon and re-run doctor";
    match Command::new("docker")
        .args(["info", "--format", "{{.ServerVersion}}"])
        .output()
    {
        Ok(output) if output.status.success() => CheckResult::ok("docker daemon", "reachable"),
        Ok(_) => CheckResult::fail("docker daemon", "daemon is not reachable", FIX),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            CheckResult::fail("docker daemon", "docker CLI not found", FIX)
        }
        Err(err) => CheckResult::fail(
            "docker daemon",
            format!("could not query docker info: {err}"),
            FIX,
        ),
    }
}

/// Probe one port by briefly binding it on loopback.
///
/// A successful bind does not guarantee the port stays free until `renzu up`;
/// this is an advisory preflight check, not a reservation.
fn check_port(port: u16) -> CheckResult {
    const FIX: &str = "stop the conflicting process or use an untracked Compose override via RENZU_COMPOSE_OVERRIDE";
    let name = format!("port {port}");
    match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => {
            drop(listener);
            CheckResult::ok(name, "available on 127.0.0.1")
        }
        Err(err) => {
            let detail = format!("unavailable on 127.0.0.1: {err}{}", port_owner_detail(port));
            CheckResult::fail(name, detail, FIX)
        }
    }
}

/// Return a human-readable suffix identifying the process owning `port`, when
/// discoverable through /proc on Linux. Empty when ownership cannot be
/// determined (including non-Linux platforms).
fn port_owner_detail(port: u16) -> String {
    let inodes: Vec<u64> = tcp_listen_inodes(port)
        .ok()
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect();
    if let Some(&first) = inodes.first() {
        if let Some((pid, cmd)) = pid_for_inode(first) {
            return format!(" (owned by pid {pid}: {cmd})");
        }
        return format!(" (owned by socket inode {first}, process not identifiable)");
    }
    String::new()
}

/// Parse /proc/net/tcp and /proc/net/tcp6 for LISTEN sockets bound to `port`,
/// returning their socket inodes.
fn tcp_listen_inodes(port: u16) -> io::Result<Vec<Vec<u64>>> {
    let hex_port = format!("{:04X}", port);
    let mut result = Vec::new();
    for file in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let mut inodes = Vec::new();
        if let Ok(contents) = std::fs::read_to_string(file) {
            for line in contents.lines().skip(1) {
                let fields: Vec<&str> = line.split_whitespace().collect();
                if fields.len() < 10 {
                    continue;
                }
                let local = fields[1];
                let state = fields[3];
                let inode = fields[9];
                if let Some((_addr, port_hex)) = local.rsplit_once(':') {
                    if port_hex.eq_ignore_ascii_case(&hex_port) && state == "0A" {
                        if let Ok(inode) = inode.parse::<u64>() {
                            inodes.push(inode);
                        }
                    }
                }
            }
        }
        result.push(inodes);
    }
    Ok(result)
}

/// Find the process that owns socket `inode` by scanning /proc/*/fd/*.
///
/// Returns the PID and first word of the command line when a file descriptor
/// points to `socket:[inode]`.
fn pid_for_inode(inode: u64) -> Option<(u32, String)> {
    let target = format!("socket:[{inode}]");
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return None;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let pid_str = file_name.to_string_lossy();
        let Ok(pid): Result<u32, _> = pid_str.parse() else {
            continue;
        };
        let fd_dir = format!("/proc/{pid}/fd");
        let Ok(fd_entries) = std::fs::read_dir(&fd_dir) else {
            continue;
        };
        for fd_entry in fd_entries.flatten() {
            if let Ok(link) = std::fs::read_link(fd_entry.path()) {
                if link.to_string_lossy() == target {
                    let cmd = std::fs::read_to_string(format!("/proc/{pid}/cmdline"))
                        .ok()
                        .and_then(|c| c.split('\0').next().map(|s| s.to_string()))
                        .unwrap_or_else(|| format!("pid {pid}"));
                    return Some((pid, cmd));
                }
            }
        }
    }
    None
}

/// Probe the reports directory without leaving files behind.
///
/// When the directory does not exist yet, the nearest existing ancestor is
/// probed and the result records that the directory will be created on first
/// use. A probe file is created with `create_new` and removed immediately.
fn check_reports_dir(reports_dir: &str) -> CheckResult {
    const FIX: &str =
        "set RENZU_REPORTS_DIR to a writable directory or fix permissions on the named path";
    let path = Path::new(reports_dir);
    if path.exists() && !path.is_dir() {
        return CheckResult::fail(
            "reports_dir",
            format!("{} exists but is not a directory", path.display()),
            FIX,
        );
    }

    let target = if path.exists() {
        path
    } else {
        path.ancestors()
            .find(|ancestor| ancestor.exists())
            .unwrap_or_else(|| Path::new("."))
    };
    let probe = target.join(format!(
        ".renzu-doctor-probe-{}-{}",
        std::process::id(),
        rand::random::<u64>()
    ));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            let detail = if target == path {
                format!("{} is writable", path.display())
            } else {
                format!(
                    "{} does not exist yet; nearest existing ancestor {} is writable",
                    path.display(),
                    target.display()
                )
            };
            CheckResult::ok("reports_dir", detail)
        }
        Err(err) => CheckResult::fail(
            "reports_dir",
            format!("{} is not writable: {err}", target.display()),
            FIX,
        ),
    }
}

/// Deeper writability check for an existing reports directory: create and
/// remove a probe subdirectory inside it, confirming the directory accepts new
/// entries (not just the parent being writable).
fn check_reports_dir_deep(reports_dir: &str) -> CheckResult {
    const FIX: &str =
        "fix permissions on the reports directory or choose a writable path via RENZU_REPORTS_DIR";
    let path = Path::new(reports_dir);
    if !path.exists() || !path.is_dir() {
        return CheckResult::skip(
            "reports_dir deep",
            "reports directory does not exist yet; shallow writability check applies",
        );
    }
    let probe = path.join(format!(".renzu-doctor-deep-{}", std::process::id()));
    match std::fs::create_dir(&probe) {
        Ok(()) => {
            let _ = std::fs::remove_dir(&probe);
            CheckResult::ok(
                "reports_dir deep",
                format!("{} accepts new entries", path.display()),
            )
        }
        Err(err) => CheckResult::fail(
            "reports_dir deep",
            format!("{} cannot accept new entries: {err}", path.display()),
            FIX,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_output() -> DoctorOutput {
        DoctorOutput {
            schema_version: DOCTOR_OUTPUT_SCHEMA_VERSION,
            target: "local".to_string(),
            ok: false,
            checks: vec![
                CheckResult::ok("config", "valid (schema version 1, target local)"),
                CheckResult::fail("docker", "docker CLI not found", "install Docker Engine"),
                CheckResult::skip("local prerequisites", "target k8s is not local"),
            ],
        }
    }

    #[test]
    fn render_doctor_text_is_deterministic_and_includes_fix() {
        let output = sample_output();
        let text = render_doctor_text(&output);
        assert_eq!(text, render_doctor_text(&output));
        assert!(text.starts_with("renzu doctor (target: local)\n"));
        assert!(text.contains("[ok] config: valid (schema version 1, target local)\n"));
        assert!(text.contains("[fail] docker: docker CLI not found\n"));
        assert!(text.contains("  fix: install Docker Engine\n"));
        assert!(text.contains("[skip] local prerequisites: target k8s is not local\n"));
    }

    #[test]
    fn json_envelope_is_versioned_and_includes_check_status() {
        let value = serde_json::to_value(sample_output()).expect("serialize doctor output");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["ok"], false);
        assert_eq!(value["target"], "local");
        assert_eq!(value["checks"][0]["status"], "ok");
        assert_eq!(value["checks"][1]["status"], "fail");
        assert_eq!(value["checks"][1]["fix"], "install Docker Engine");
        assert_eq!(value["checks"][2]["status"], "skip");
    }

    #[test]
    fn check_port_detects_a_bound_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
        let port = listener.local_addr().expect("local addr").port();
        let result = check_port(port);
        assert_eq!(result.status, CheckStatus::Fail);
        assert_eq!(result.name, format!("port {port}"));
        assert!(result.fix.is_some());
    }

    #[test]
    fn check_reports_dir_accepts_writable_dir_and_leaves_no_probe() {
        let dir = std::env::temp_dir().join(format!(
            "renzu-doctor-unit-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).expect("create temp reports dir");
        let result = check_reports_dir(dir.to_str().expect("utf8 temp path"));
        assert_eq!(result.status, CheckStatus::Ok);
        assert_eq!(
            std::fs::read_dir(&dir).expect("read dir").count(),
            0,
            "probe file must be removed"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_reports_dir_rejects_a_file_path() {
        let file = std::env::temp_dir().join(format!(
            "renzu-doctor-unit-file-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::write(&file, "not a directory").expect("create temp file");
        let result = check_reports_dir(file.to_str().expect("utf8 temp path"));
        assert_eq!(result.status, CheckStatus::Fail);
        assert!(result.detail.contains("not a directory"));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn parse_command_version_extracts_dotted_version() {
        assert_eq!(
            parse_command_version(b"Docker version 27.0.0, build fb31561155"),
            "v27.0.0"
        );
        assert_eq!(
            parse_command_version(b"Docker Compose version v2.27.0"),
            "v2.27.0"
        );
        assert_eq!(
            parse_command_version(b"some random output without version"),
            "unknown"
        );
        assert_eq!(parse_command_version(b""), "unknown");
    }

    #[test]
    fn check_config_keys_reports_unset_optional_keys() {
        let mut all_set = base_test_config();
        all_set.fault_api_token = Some("tok".to_string());
        all_set.grafana_user = Some("admin".to_string());
        all_set.grafana_password = Some("pass".to_string());
        let result = check_config_keys(&all_set);
        assert_eq!(result.status, CheckStatus::Ok);
        assert!(result
            .detail
            .contains("all significant optional keys configured"));

        let mut missing_token = base_test_config();
        missing_token.fault_api_token = None;
        missing_token.grafana_user = Some("admin".to_string());
        missing_token.grafana_password = Some("pass".to_string());
        let result = check_config_keys(&missing_token);
        assert_eq!(result.status, CheckStatus::Skip);
        assert!(result.detail.contains("fault_api_token"));

        let mut missing_all = base_test_config();
        missing_all.fault_api_token = None;
        missing_all.grafana_user = None;
        missing_all.grafana_password = None;
        let result = check_config_keys(&missing_all);
        assert_eq!(result.status, CheckStatus::Skip);
        assert!(result.detail.contains("fault_api_token"));
        assert!(result.detail.contains("grafana_user"));
        assert!(result.detail.contains("grafana_password"));
    }

    #[test]
    fn check_reports_dir_deep_accepts_writable_dir() {
        let dir = std::env::temp_dir().join(format!(
            "renzu-doctor-deep-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).expect("create temp reports dir");
        let result = check_reports_dir_deep(dir.to_str().expect("utf8 temp path"));
        assert_eq!(result.status, CheckStatus::Ok);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_reports_dir_deep_skips_missing_dir() {
        let missing = std::env::temp_dir().join(format!(
            "renzu-doctor-deep-missing-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let result = check_reports_dir_deep(missing.to_str().expect("utf8 temp path"));
        assert_eq!(result.status, CheckStatus::Skip);
    }

    fn base_test_config() -> Config {
        Config {
            compose_file: None,
            fault_api_token: None,
            fault_ttl_seconds: Some(300),
            target: "local".to_string(),
            kustomize_dir: None,
            registry: "ghcr.io/mavomen".to_string(),
            tempo_url: "http://127.0.0.1:3200".to_string(),
            grafana_url: "http://127.0.0.1:3000".to_string(),
            grafana_user: None,
            grafana_password: None,
            reports_dir: "./reports".to_string(),
            environment: "local".to_string(),
            log_level: "info".to_string(),
        }
    }
}
