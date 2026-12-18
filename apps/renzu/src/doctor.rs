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
    let mut checks = vec![check_config(config)];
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

fn check_docker_cli() -> CheckResult {
    const FIX: &str = "install Docker Engine with Compose V2, then re-run doctor";
    match Command::new("docker").arg("--version").output() {
        Ok(output) if output.status.success() => CheckResult::ok("docker", "CLI available"),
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
        Ok(output) if output.status.success() => CheckResult::ok("compose", "Compose V2 available"),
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
        Err(err) => CheckResult::fail(name, format!("unavailable on 127.0.0.1: {err}"), FIX),
    }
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
}
