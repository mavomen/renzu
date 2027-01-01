use renzu::run;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

#[test]
fn help_exits_zero() {
    assert_eq!(run(["renzu", "--help"]), ExitCode::from(0));
}

#[test]
fn no_subcommand_exits_non_zero() {
    assert_ne!(run(["renzu"]), ExitCode::from(0));
}

#[test]
fn unknown_subcommand_exits_non_zero() {
    assert_ne!(run(["renzu", "bogus"]), ExitCode::from(0));
}

#[test]
fn invalid_arg_exits_non_zero() {
    assert_ne!(run(["renzu", "up", "--bogus"]), ExitCode::from(0));
}

#[test]
fn scenario_subcommands_exit_codes_match_behavior() {
    // `scenario list` succeeds and prints known scenario names to stdout.
    let list = run(["renzu", "scenario", "list"]);
    assert_eq!(list, ExitCode::from(0));

    // `scenario run` with an unknown scenario fails with exit 1.
    let run_unknown = run(["renzu", "scenario", "run", "no-such-scenario"]);
    assert_eq!(run_unknown, ExitCode::from(1));

    // `load-test` requires --rate or --concurrency before scenario validation;
    // an unknown scenario with a valid workload fails with exit 2 (Usage).
    let load_unknown = run([
        "renzu",
        "load-test",
        "--scenario",
        "no-such-scenario",
        "--rate",
        "1",
    ]);
    assert_eq!(load_unknown, ExitCode::from(2));
}

#[test]
fn scenario_run_without_fault_token_fails_actionably() {
    let mut command = renzu();
    command
        .env_remove("RENZU_FAULT_API_TOKEN")
        .args(["scenario", "run", "db-latency"]);
    let output = command.output().expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("RENZU_FAULT_API_TOKEN"),
        "stderr missing token guidance: {stderr}"
    );
}

#[test]
fn scenario_list_prints_names_to_stdout_with_empty_stderr() {
    let bin = std::env::var("CARGO_BIN_EXE_renzu")
        .expect("CARGO_BIN_EXE_renzu is set by cargo for integration tests");
    let output = std::process::Command::new(&bin)
        .arg("scenario")
        .arg("list")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("baseline"),
        "stdout missing scenario: {stdout}"
    );
    assert!(
        stdout.contains("otel-collector-down"),
        "stdout missing scenario: {stdout}"
    );
    assert!(
        stdout.contains("db-connection-failure"),
        "stdout missing scenario: {stdout}"
    );
}

#[test]
fn report_unknown_run_id_exits_one() {
    let output = renzu()
        .arg("report")
        .arg("show")
        .arg("does-not-exist")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown run id: does-not-exist"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn report_reads_saved_report() {
    let run_id = "report-test-run";
    let reports_dir = workspace_root().join("reports");
    fs::create_dir_all(&reports_dir).expect("create reports dir");
    let report_path = reports_dir.join(format!("{run_id}.json"));
    let json = r#"{"run_id":"report-test-run","scenario":"baseline","start_time":"2026-01-01T00:00:00Z","duration_secs":10,"completion_status":"complete","workload":{"scenario":"baseline","duration_secs":10,"kind":"rate","value":20,"url":"http://127.0.0.1:8080/health"},"counts":{"total":100,"successful":95,"failed":5},"latency":{"count":100,"min_ms":1.0,"max_ms":50.0,"mean_ms":10.0,"p50_ms":9.0,"p95_ms":20.0,"p99_ms":40.0},"throughput_rps":10.0,"telemetry_references":[],"warnings":["missing telemetry: trace IDs are not collected in F-018"],"schema_version":1}"#;
    fs::write(&report_path, json).expect("write report fixture");
    let output = renzu()
        .arg("report")
        .arg("show")
        .arg(run_id)
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(run_id), "stdout missing run id: {stdout}");
    assert!(
        stdout.contains("baseline"),
        "stdout missing scenario: {stdout}"
    );
    let _ = fs::remove_file(&report_path);
    let _ = fs::remove_dir(&reports_dir);
}

#[test]
fn compare_unknown_run_id_exits_one() {
    let output = renzu()
        .arg("compare")
        .arg("does-not-exist")
        .arg("also-missing")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown run id: does-not-exist"),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn compare_prints_delta_table() {
    let run_a = "compare-left";
    let run_b = "compare-right";
    let reports_dir = workspace_root().join("reports");
    fs::create_dir_all(&reports_dir).expect("create reports dir");
    let write = |run_id: &str,
                 scenario: &str,
                 kind: &str,
                 value: u64,
                 throughput: f64,
                 total: u64| {
        let path = reports_dir.join(format!("{run_id}.json"));
        let json = format!(
            r#"{{
  "run_id": "{run_id}",
  "scenario": "{scenario}",
  "start_time": "2026-01-01T00:00:00Z",
  "duration_secs": 10,
  "completion_status": "complete",
  "workload": {{"scenario": "{scenario}", "duration_secs": 10, "kind": "{kind}", "value": {value}, "url": "http://127.0.0.1:8080/health"}},
  "counts": {{"total": {total}, "successful": {total}, "failed": 0}},
  "latency": {{"count": {total}, "min_ms": 1.0, "max_ms": 10.0, "mean_ms": 5.0, "p50_ms": 5.0, "p95_ms": 9.0, "p99_ms": 10.0}},
  "throughput_rps": {throughput},
  "telemetry_references": [],
  "warnings": [],
  "schema_version": 1
}}"#
        );
        fs::write(&path, json).expect("write report fixture");
    };
    write(run_a, "baseline", "rate", 20, 10.0, 100);
    write(run_b, "baseline", "rate", 20, 12.0, 120);

    let output = renzu()
        .arg("compare")
        .arg(run_a)
        .arg(run_b)
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Performance comparison"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains(run_a), "stdout missing run a: {stdout}");
    assert!(stdout.contains(run_b), "stdout missing run b: {stdout}");
    assert!(
        stdout.contains("baseline"),
        "stdout missing scenario: {stdout}"
    );
    assert!(
        stdout.contains("+20.00%"),
        "stdout missing throughput delta: {stdout}"
    );
    assert!(
        !stdout.contains("incompatible"),
        "unexpected incompatible warning: {stdout}"
    );

    let _ = fs::remove_file(reports_dir.join(format!("{run_a}.json")));
    let _ = fs::remove_file(reports_dir.join(format!("{run_b}.json")));
    let _ = fs::remove_dir(&reports_dir);
}

#[test]
fn compare_flags_incompatible_runs() {
    let run_a = "compare-left-incompat";
    let run_b = "compare-right-incompat";
    let reports_dir = workspace_root().join("reports");
    fs::create_dir_all(&reports_dir).expect("create reports dir");
    let write = |run_id: &str,
                 scenario: &str,
                 kind: &str,
                 value: u64,
                 throughput: f64,
                 total: u64| {
        let path = reports_dir.join(format!("{run_id}.json"));
        let json = format!(
            r#"{{
  "run_id": "{run_id}",
  "scenario": "{scenario}",
  "start_time": "2026-01-01T00:00:00Z",
  "duration_secs": 10,
  "completion_status": "complete",
  "workload": {{"scenario": "{scenario}", "duration_secs": 10, "kind": "{kind}", "value": {value}, "url": "http://127.0.0.1:8080/health"}},
  "counts": {{"total": {total}, "successful": {total}, "failed": 0}},
  "latency": {{"count": {total}, "min_ms": 1.0, "max_ms": 10.0, "mean_ms": 5.0, "p50_ms": 5.0, "p95_ms": 9.0, "p99_ms": 10.0}},
  "throughput_rps": {throughput},
  "telemetry_references": [],
  "warnings": [],
  "schema_version": 1
}}"#
        );
        fs::write(&path, json).expect("write report fixture");
    };
    write(run_a, "baseline", "rate", 20, 10.0, 100);
    write(run_b, "faulted", "rate", 20, 8.0, 80);

    let output = renzu()
        .arg("compare")
        .arg(run_a)
        .arg(run_b)
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("incompatible"),
        "stdout missing incompatible warning: {stdout}"
    );
    assert!(
        stdout.contains("WARNING"),
        "stdout missing warning prefix: {stdout}"
    );
    assert!(
        stdout.contains("scenario differs"),
        "stdout missing scenario reason: {stdout}"
    );
    assert!(stdout.contains(run_a), "stdout missing run a: {stdout}");
    assert!(stdout.contains(run_b), "stdout missing run b: {stdout}");

    let _ = fs::remove_file(reports_dir.join(format!("{run_a}.json")));
    let _ = fs::remove_file(reports_dir.join(format!("{run_b}.json")));
    let _ = fs::remove_dir(&reports_dir);
}

#[test]
fn config_validate_exits_zero_with_defaults() {
    let output = renzu()
        .arg("config")
        .arg("validate")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("config OK"),
        "stdout missing 'config OK': {stdout}"
    );
    // The fault token set by `renzu()` must never appear in cleartext.
    assert!(
        !stdout.contains(LOCAL_FAULT_API_TOKEN),
        "fault token leaked in validate output: {stdout}"
    );
}

#[test]
fn config_validate_redacts_secrets() {
    let output = renzu()
        .env("RENZU_GRAFANA_USER", "admin")
        .env("RENZU_GRAFANA_PASSWORD", "super-secret-password")
        .arg("config")
        .arg("validate")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("fault_api_token: [REDACTED]"),
        "stdout missing token redaction: {stdout}"
    );
    assert!(
        stdout.contains("grafana_password: [REDACTED]"),
        "stdout missing password redaction: {stdout}"
    );
    assert!(
        !stdout.contains("super-secret-password"),
        "password leaked in validate output: {stdout}"
    );
    assert!(
        !stdout.contains(LOCAL_FAULT_API_TOKEN),
        "fault token leaked in validate output: {stdout}"
    );
}

#[test]
fn config_validate_malformed_config_file_exits_two() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    fs::write(&config_path, "{not valid json").expect("write malformed config fixture");
    let output = renzu()
        .env("RENZU_CONFIG_FILE", &config_path)
        .arg("config")
        .arg("validate")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("malformed"),
        "stderr missing malformed hint: {stderr}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_validate_invalid_ttl_exits_two() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    fs::write(&config_path, r#"{"fault_ttl_seconds": 0}"#).expect("write config fixture");
    let output = renzu()
        .env("RENZU_CONFIG_FILE", &config_path)
        .arg("config")
        .arg("validate")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fault_ttl_seconds"),
        "stderr missing ttl hint: {stderr}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_validate_valid_config_file_exits_zero() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    fs::write(
        &config_path,
        r#"{"tempo_url":"http://tempo:9464","log_level":"debug"}"#,
    )
    .expect("write config fixture");
    let output = renzu()
        .env("RENZU_CONFIG_FILE", &config_path)
        .arg("config")
        .arg("validate")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("http://tempo:9464"), "stdout: {stdout}");
    assert!(stdout.contains("debug"), "stdout: {stdout}");
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_validate_reports_config_schema_and_derived_ttl() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    fs::write(&config_path, r#"{"fault_api_token":"validate-secret"}"#)
        .expect("write config fixture");

    let output = renzu()
        .arg("--config")
        .arg(&config_path)
        .args(["config", "validate"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("config schema version: 1"),
        "stdout missing config schema: {stdout}"
    );
    assert!(
        stdout.contains("fault_ttl_seconds: 300 (derived)"),
        "stdout missing derived TTL: {stdout}"
    );
    assert!(
        !stdout.contains("validate-secret"),
        "config token leaked: {stdout}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_flag_overrides_invalid_config_file_env() {
    let config_dir = temp_config_dir();
    let flag_path = config_dir.join("flag-config.json");
    let env_path = config_dir.join("missing-env-config.json");
    fs::write(&flag_path, r#"{"tempo_url":"http://flag:9464"}"#)
        .expect("write flag config fixture");

    let output = renzu()
        .arg("--config")
        .arg(&flag_path)
        .env("RENZU_CONFIG_FILE", &env_path)
        .args(["config", "validate"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "--config should win over RENZU_CONFIG_FILE: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("http://flag:9464"),
        "stdout missing flag config value: {stdout}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_flag_missing_file_exits_two() {
    let config_dir = temp_config_dir();
    let missing = config_dir.join("missing-flag-config.json");

    let output = renzu()
        .arg("--config")
        .arg(&missing)
        .args(["config", "validate"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("config file not found"),
        "stderr missing missing-file hint: {stderr}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn config_env_overrides_config_file() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    fs::write(&config_path, r#"{"tempo_url":"http://file:9464"}"#).expect("write config fixture");

    let output = renzu()
        .env("RENZU_CONFIG_FILE", &config_path)
        .env("RENZU_TEMPO_URL", "http://env:9464")
        .args(["config", "validate"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("http://env:9464"),
        "stdout missing env config value: {stdout}"
    );
    assert!(
        !stdout.contains("http://file:9464"),
        "env should override config file: {stdout}"
    );
    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn invalid_fault_ttl_env_exits_two() {
    for invalid in ["0", "abc"] {
        let output = renzu()
            .env("RENZU_FAULT_TTL_SECONDS", invalid)
            .args(["config", "validate"])
            .output()
            .expect("execute renzu");
        assert_eq!(output.status.code(), Some(2), "invalid TTL: {invalid}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("fault_ttl_seconds") || stderr.contains("RENZU_FAULT_TTL_SECONDS"),
            "stderr missing TTL hint for {invalid}: {stderr}"
        );
    }
}

#[test]
fn lifecycle_target_flag_is_validated_as_config() {
    let output = renzu()
        .args(["up", "--target", "production"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("target"),
        "stderr missing target hint: {stderr}"
    );
}

#[test]
fn report_uses_reports_dir_from_config_file() {
    let config_dir = temp_config_dir();
    let reports_dir = temp_reports_dir();
    let config_path = config_dir.join("renzu.json");
    let config = serde_json::json!({ "reports_dir": reports_dir.to_string_lossy() });
    fs::write(&config_path, config.to_string()).expect("write config fixture");
    write_report_fixture(&reports_dir, "config-dir-run", "baseline", 10, 0, 2.0, 1);

    let output = renzu()
        .arg("--config")
        .arg(&config_path)
        .env_remove("RENZU_REPORTS_DIR")
        .args(["report", "show", "config-dir-run", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "config reports_dir should be used: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid report JSON");
    assert_eq!(value["run_id"], "config-dir-run");
    let _ = fs::remove_dir_all(&config_dir);
    let _ = fs::remove_dir_all(&reports_dir);
}

#[test]
fn doctor_text_and_json_use_versioned_output() {
    let config_dir = temp_config_dir();
    let reports_dir = temp_reports_dir();
    let config_path = config_dir.join("renzu.json");
    let config = serde_json::json!({
        "target": "local",
        "reports_dir": reports_dir.to_string_lossy(),
    });
    fs::write(&config_path, config.to_string()).expect("write config fixture");

    let text = renzu()
        .arg("--config")
        .arg(&config_path)
        .env_remove("RENZU_REPORTS_DIR")
        .arg("doctor")
        .output()
        .expect("execute renzu");
    assert!(
        matches!(text.status.code(), Some(0) | Some(1)),
        "doctor must not hit a config error: {}",
        String::from_utf8_lossy(&text.stderr)
    );
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(
        stdout.starts_with("renzu doctor (target: local)\n"),
        "unexpected doctor text: {stdout}"
    );
    assert!(
        stdout.contains("[ok] config:"),
        "missing config check: {stdout}"
    );

    let json = renzu()
        .arg("--config")
        .arg(&config_path)
        .env_remove("RENZU_REPORTS_DIR")
        .args(["doctor", "--json"])
        .output()
        .expect("execute renzu");
    assert!(
        matches!(json.status.code(), Some(0) | Some(1)),
        "doctor --json must not hit a config error: {}",
        String::from_utf8_lossy(&json.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("stdout must be doctor JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    let checks = value["checks"].as_array().expect("checks array");
    assert!(checks.len() >= 2, "expected multiple checks: {checks:?}");
    assert_eq!(checks[0]["name"], "config");
    assert_eq!(checks[0]["status"], "ok");

    let _ = fs::remove_dir_all(&config_dir);
    let _ = fs::remove_dir_all(&reports_dir);
}

#[test]
fn doctor_reports_unwritable_reports_dir_with_fix() {
    let config_dir = temp_config_dir();
    let config_path = config_dir.join("renzu.json");
    let config = serde_json::json!({ "reports_dir": "/proc/renzu-doctor-no-write" });
    fs::write(&config_path, config.to_string()).expect("write config fixture");

    let output = renzu()
        .arg("--config")
        .arg(&config_path)
        .env_remove("RENZU_REPORTS_DIR")
        .args(["doctor", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(1));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be doctor JSON");
    assert_eq!(value["ok"], false);
    let checks = value["checks"].as_array().expect("checks array");
    let reports = checks
        .iter()
        .find(|check| check["name"] == "reports_dir")
        .expect("reports_dir check");
    assert_eq!(reports["status"], "fail");
    assert!(reports["fix"].as_str().is_some());

    let _ = fs::remove_dir_all(&config_dir);
}

#[test]
fn doctor_invalid_config_exits_two_without_stdout() {
    for args in [vec!["doctor"], vec!["doctor", "--json"]] {
        let output = renzu()
            .env_remove("RENZU_CONFIG_FILE")
            .env("RENZU_FAULT_TTL_SECONDS", "0")
            .args(args)
            .output()
            .expect("execute renzu");
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty(), "stdout: {:?}", output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("fault_ttl_seconds") && stderr.contains("fix:"),
            "stderr missing actionable config error: {stderr}"
        );
    }

    let output = renzu()
        .env_remove("RENZU_CONFIG_FILE")
        .env("RENZU_FAULT_TTL_SECONDS", "0")
        .args(["config", "validate"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fix:"),
        "startup error should include a fix hint: {stderr}"
    );
}

#[test]
fn doctor_never_prints_secrets() {
    let config_dir = temp_config_dir();
    let reports_dir = temp_reports_dir();
    let config_path = config_dir.join("renzu.json");
    let config = serde_json::json!({
        "reports_dir": reports_dir.to_string_lossy(),
        "fault_api_token": "doctor-token-canary",
        "grafana_password": "doctor-password-canary",
    });
    fs::write(&config_path, config.to_string()).expect("write config fixture");

    let output = renzu()
        .arg("--config")
        .arg(&config_path)
        .env_remove("RENZU_REPORTS_DIR")
        .args(["doctor", "--json"])
        .output()
        .expect("execute renzu");
    assert!(matches!(output.status.code(), Some(0) | Some(1)));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!combined.contains("doctor-token-canary"), "token leaked");
    assert!(
        !combined.contains("doctor-password-canary"),
        "password leaked"
    );

    let _ = fs::remove_dir_all(&config_dir);
    let _ = fs::remove_dir_all(&reports_dir);
}

fn temp_config_dir() -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("renzu-config-cli-test-{nanos}"));
    fs::create_dir_all(&dir).expect("create temp config dir");
    dir
}

static NEXT_CONTRACT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_reports_dir() -> PathBuf {
    let n = NEXT_CONTRACT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("renzu-contract-cli-test-{nanos}-{n}"));
    fs::create_dir_all(&dir).expect("create temp reports dir");
    dir
}

fn write_report_fixture(
    dir: &Path,
    run_id: &str,
    scenario: &str,
    total: u64,
    failed: u64,
    throughput: f64,
    schema_version: u32,
) {
    let successful = total - failed;
    let json = format!(
        r#"{{
  "run_id": "{run_id}",
  "scenario": "{scenario}",
  "start_time": "2026-01-01T00:00:00Z",
  "duration_secs": 10,
  "completion_status": "complete",
  "workload": {{"scenario": "{scenario}", "duration_secs": 10, "kind": "rate", "value": 20, "url": "http://127.0.0.1:8080/health"}},
  "counts": {{"total": {total}, "successful": {successful}, "failed": {failed}}},
  "latency": {{"count": {total}, "min_ms": 1.0, "max_ms": 10.0, "mean_ms": 5.0, "p50_ms": 5.0, "p95_ms": 9.0, "p99_ms": 10.0}},
  "throughput_rps": {throughput},
  "telemetry_references": [],
  "warnings": [],
  "schema_version": {schema_version}
}}"#
    );
    fs::write(dir.join(format!("{run_id}.json")), json).expect("write report fixture");
}

fn renzu_with_reports(dir: &Path) -> std::process::Command {
    let mut command = renzu();
    command.env("RENZU_REPORTS_DIR", dir);
    command
}

/// Run `renzu` with the current directory set to `dir`, so that `renzu init`
/// creates files in an isolated location rather than the workspace root.
fn renzu_in_dir(dir: &Path) -> std::process::Command {
    let mut command = renzu();
    command.current_dir(dir);
    command
}

fn assert_failure(output: &std::process::Output, marker: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(1),
        "expected command failure, stderr: {stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "failure must not write to stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        stderr.contains(marker),
        "stderr missing {marker:?}: {stderr}"
    );
}

const LOCAL_GRAFANA_USER: &str = "admin";
const LOCAL_GRAFANA_PASSWORD: &str = "admin";
const LOCAL_FAULT_API_TOKEN: &str = "local-fault-token";

fn compose_command() -> std::process::Command {
    let mut command = std::process::Command::new("docker");
    command
        .arg("compose")
        .args(["-f", "compose.yaml", "-f", "compose.local.yaml"])
        .env("GF_SECURITY_ADMIN_USER", LOCAL_GRAFANA_USER)
        .env("GF_SECURITY_ADMIN_PASSWORD", LOCAL_GRAFANA_PASSWORD);
    command
}

fn docker_compose_available() -> bool {
    let docker_version = std::process::Command::new("docker")
        .arg("version")
        .arg("--format")
        .arg("{{.Server.Version}}")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    if !docker_version {
        return false;
    }

    let compose_config = compose_command()
        .arg("config")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);
    if !compose_config {
        return false;
    }

    let output = match compose_command()
        .arg("config")
        .arg("--format")
        .arg("json")
        .output()
    {
        Ok(o) => o,
        Err(_) => return false,
    };

    if !output.status.success() {
        return false;
    }

    let config: serde_json::Value = match serde_json::from_slice(&output.stdout) {
        Ok(v) => v,
        Err(_) => return false,
    };

    let services = match config.get("services").and_then(|s| s.as_object()) {
        Some(s) => s,
        None => return false,
    };

    let images_output = match std::process::Command::new("docker")
        .arg("images")
        .arg("--format")
        .arg("{{.Repository}}:{{.Tag}}")
        .output()
    {
        Ok(o) => o,
        Err(_) => return false,
    };

    let available_images: HashSet<String> = String::from_utf8_lossy(&images_output.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect();

    for (_, service) in services {
        if let Some(build) = service.get("build") {
            let image_name = if let Some(ctx) = build.get("context").and_then(|c| c.as_str()) {
                let dockerfile = build
                    .get("dockerfile")
                    .and_then(|d| d.as_str())
                    .unwrap_or("Dockerfile");
                let path = std::path::Path::new(ctx).join(dockerfile);
                if path.exists() {
                    let name = std::path::Path::new(ctx)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("unknown");
                    format!("renzu-{name}:latest")
                } else {
                    continue;
                }
            } else {
                continue;
            };
            if !available_images.contains(&image_name) {
                return false;
            }
        } else if let Some(image) = service.get("image").and_then(|i| i.as_str()) {
            if !available_images.contains(image) {
                return false;
            }
        }
    }

    true
}

fn renzu() -> std::process::Command {
    let bin = std::env::var("CARGO_BIN_EXE_renzu")
        .expect("CARGO_BIN_EXE_renzu is set by cargo for integration tests");
    let mut cmd = std::process::Command::new(bin);
    cmd.current_dir(workspace_root())
        .env("GF_SECURITY_ADMIN_USER", LOCAL_GRAFANA_USER)
        .env("GF_SECURITY_ADMIN_PASSWORD", LOCAL_GRAFANA_PASSWORD)
        .env("RENZU_FAULT_API_TOKEN", LOCAL_FAULT_API_TOKEN);
    cmd
}

/// Workspace root, where `compose.yaml` lives relative to the renzu crate.
fn workspace_root() -> PathBuf {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR is set for integration tests");
    PathBuf::from(manifest_dir).join("../..")
}

#[test]
fn up_status_down_lifecycle() {
    if !docker_compose_available() {
        eprintln!("skipping up/status/down lifecycle test: docker compose is not available");
        return;
    }
    let up = renzu()
        .arg("up")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        up.status.code(),
        Some(0),
        "renzu up failed: {}",
        String::from_utf8_lossy(&up.stderr)
    );
    let up_out = String::from_utf8_lossy(&up.stdout);
    for marker in [
        "environment ready (target: local)",
        "Grafana:  http://127.0.0.1:3000",
        "Gateway:  http://127.0.0.1:8080/health",
        "Status:   renzu status",
        "Down:     renzu down",
        "Troubleshooting: renzu doctor",
    ] {
        assert!(
            up_out.contains(marker),
            "up output missing marker {marker:?}: {up_out}"
        );
    }
    let status = renzu()
        .arg("status")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(status.status.code(), Some(0));
    let status_out = String::from_utf8_lossy(&status.stdout);
    assert!(
        status_out.contains("tempo"),
        "status output missing tempo: {status_out}"
    );
    assert!(
        status_out.contains("otel-collector"),
        "status output missing otel-collector: {status_out}"
    );
    let down = renzu()
        .arg("down")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        down.status.code(),
        Some(0),
        "renzu down failed: {}",
        String::from_utf8_lossy(&down.stderr)
    );
}

#[test]
fn up_with_missing_compose_file_exits_one() {
    if !docker_compose_available() {
        eprintln!("skipping compose-file error test: docker compose is not available");
        return;
    }
    let output = renzu()
        .arg("up")
        .arg("--compose-file")
        .arg("no-such-compose-file.yaml")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("docker compose up -d failed"),
        "stderr missing compose failure: {stderr}"
    );
    assert!(
        stderr.contains("renzu doctor") || stderr.contains("fix:"),
        "stderr missing actionable fix: {stderr}"
    );
}

#[test]
fn otel_collector_down_scenario_repro_and_recovery() {
    if !docker_compose_available() {
        eprintln!("skipping otel-collector-down scenario test: docker compose is not available");
        return;
    }
    let up = renzu()
        .arg("up")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        up.status.code(),
        Some(0),
        "renzu up failed: {}",
        String::from_utf8_lossy(&up.stderr)
    );

    // The telemetry collector is unavailable: the app still responds, so the
    // scenario completes successfully (exit 0).
    let run = renzu()
        .arg("scenario")
        .arg("run")
        .arg("otel-collector-down")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        run.status.code(),
        Some(0),
        "otel-collector-down scenario failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    let down = renzu()
        .arg("down")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        down.status.code(),
        Some(0),
        "renzu down failed: {}",
        String::from_utf8_lossy(&down.stderr)
    );
}

#[test]
fn db_connection_failure_scenario_repro_and_recovery() {
    if !docker_compose_available() {
        eprintln!("skipping db-connection-failure scenario test: docker compose is not available");
        return;
    }
    let up = renzu()
        .arg("up")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        up.status.code(),
        Some(0),
        "renzu up failed: {}",
        String::from_utf8_lossy(&up.stderr)
    );

    // The database connection is down: the gateway degrades but still
    // responds, so the scenario completes successfully (exit 0).
    let run = renzu()
        .arg("scenario")
        .arg("run")
        .arg("db-connection-failure")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        run.status.code(),
        Some(0),
        "db-connection-failure scenario failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    let down = renzu()
        .arg("down")
        .output()
        .expect("failed to execute renzu binary");
    assert_eq!(
        down.status.code(),
        Some(0),
        "renzu down failed: {}",
        String::from_utf8_lossy(&down.stderr)
    );
}

#[test]
fn report_text_and_json_success_have_stable_markers() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "contract-report", "baseline", 100, 0, 10.0, 1);

    let text = renzu_with_reports(&dir)
        .args(["report", "show", "contract-report"])
        .output()
        .expect("execute renzu");
    assert_eq!(text.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&text.stderr).is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&text.stderr)
    );
    let stdout = String::from_utf8_lossy(&text.stdout);
    for marker in [
        "Report for run contract-report",
        "schema version:    1",
        "scenario:          baseline",
        "requests:          100 total, 100 successful, 0 failed",
        "throughput:        10.00 req/s",
        "latency p95:       9.00 ms",
    ] {
        assert!(stdout.contains(marker), "text missing {marker:?}: {stdout}");
    }

    let json = renzu_with_reports(&dir)
        .args(["report", "show", "contract-report", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(json.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("stdout must be valid report JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["run_id"], "contract-report");
    assert_eq!(value["scenario"], "baseline");
    assert_eq!(value["counts"]["total"], 100);
}

#[test]
fn report_text_and_json_unknown_run_exit_one() {
    let dir = temp_reports_dir();
    for extra in [None, Some("--json")] {
        let mut command = renzu_with_reports(&dir);
        command.args(["report", "show", "missing-report"]);
        if let Some(flag) = extra {
            command.arg(flag);
        }
        assert_failure(
            &command.output().expect("execute renzu"),
            "unknown run id: missing-report",
        );
    }
}

#[test]
fn report_rejects_unsupported_schema_and_corrupt_json() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "future-report", "baseline", 10, 0, 10.0, 2);
    fs::write(dir.join("broken.json"), "{not json").expect("write corrupt fixture");

    for (run_id, marker) in [
        ("future-report", "unsupported report schema_version 2"),
        ("broken", "parse report"),
    ] {
        for extra in [None, Some("--json")] {
            let mut command = renzu_with_reports(&dir);
            command.args(["report", "show", run_id]);
            if let Some(flag) = extra {
                command.arg(flag);
            }
            let output = command.output().expect("execute renzu");
            assert_failure(&output, marker);
            if run_id == "future-report" {
                let stderr = String::from_utf8_lossy(&output.stderr);
                assert!(
                    stderr.contains("supported version is 1"),
                    "stderr missing guidance: {stderr}"
                );
            }
        }
    }
}

#[test]
fn compare_json_success_has_versioned_envelope() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "cmp-left", "baseline", 100, 0, 10.0, 1);
    write_report_fixture(&dir, "cmp-right", "baseline", 120, 0, 12.0, 1);

    let output = renzu_with_reports(&dir)
        .args(["compare", "cmp-left", "cmp-right", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&output.stderr).is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid comparison JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["left_run_id"], "cmp-left");
    assert_eq!(value["right_run_id"], "cmp-right");
    assert_eq!(value["compatible"], true);
    assert!(value["incompatibility_reason"].is_null());
    assert_eq!(value["deltas"]["throughput_rps"]["absolute"], 2.0);
    assert_eq!(value["deltas"]["total"]["absolute"], 20.0);
}

#[test]
fn compare_json_flags_incompatible_runs() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "cmp-incompat-left", "baseline", 100, 0, 10.0, 1);
    write_report_fixture(&dir, "cmp-incompat-right", "faulted", 80, 0, 8.0, 1);

    let output = renzu_with_reports(&dir)
        .args([
            "compare",
            "cmp-incompat-left",
            "cmp-incompat-right",
            "--json",
        ])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid comparison JSON");
    assert_eq!(value["compatible"], false);
    assert!(
        value["incompatibility_reason"]
            .as_str()
            .is_some_and(|reason| reason.contains("scenario differs")),
        "unexpected reason: {}",
        value["incompatibility_reason"]
    );
}

#[test]
fn compare_text_and_json_unknown_run_exit_one() {
    let dir = temp_reports_dir();
    for extra in [None, Some("--json")] {
        let mut command = renzu_with_reports(&dir);
        command.args(["compare", "missing-left", "missing-right"]);
        if let Some(flag) = extra {
            command.arg(flag);
        }
        assert_failure(
            &command.output().expect("execute renzu"),
            "unknown run id: missing-left",
        );
    }
}

#[test]
fn compare_rejects_unsupported_schema() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "cmp-supported", "baseline", 100, 0, 10.0, 1);
    write_report_fixture(&dir, "cmp-future", "baseline", 100, 0, 10.0, 2);

    for extra in [None, Some("--json")] {
        let mut command = renzu_with_reports(&dir);
        command.args(["compare", "cmp-supported", "cmp-future"]);
        if let Some(flag) = extra {
            command.arg(flag);
        }
        assert_failure(
            &command.output().expect("execute renzu"),
            "unsupported report schema_version 2",
        );
    }
}

#[test]
fn diagnose_text_and_json_success_have_stable_markers() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "diag-run", "baseline", 100, 10, 8.0, 1);

    let text = renzu_with_reports(&dir)
        .args(["diagnose", "diag-run"])
        .output()
        .expect("execute renzu");
    assert_eq!(text.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&text.stdout);
    for marker in [
        "Diagnosis for run diag-run",
        "hypotheses:",
        "elevated-error-rate",
        "kind: inference",
    ] {
        assert!(stdout.contains(marker), "text missing {marker:?}: {stdout}");
    }

    let json = renzu_with_reports(&dir)
        .args(["diagnose", "diag-run", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(json.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("stdout must be valid diagnosis JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["run_id"], "diag-run");
    assert_eq!(value["insufficient_data"], false);
    assert!(
        value["hypotheses"]
            .as_array()
            .is_some_and(|items| items.iter().any(|h| h["id"] == "elevated-error-rate")),
        "unexpected hypotheses: {}",
        value["hypotheses"]
    );
}

#[test]
fn diagnose_text_and_json_insufficient_data_exit_zero() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "diag-empty", "baseline", 0, 0, 0.0, 1);

    let text = renzu_with_reports(&dir)
        .args(["diagnose", "diag-empty"])
        .output()
        .expect("execute renzu");
    assert_eq!(text.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(
        stdout.contains("insufficient data: no requests recorded"),
        "stdout: {stdout}"
    );

    let json = renzu_with_reports(&dir)
        .args(["diagnose", "diag-empty", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(json.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("stdout must be valid diagnosis JSON");
    assert_eq!(value["insufficient_data"], true);
    assert_eq!(value["hypotheses"].as_array().map(Vec::len), Some(0));
}

#[test]
fn diagnose_text_and_json_unknown_run_exit_one() {
    let dir = temp_reports_dir();
    for extra in [None, Some("--json")] {
        let mut command = renzu_with_reports(&dir);
        command.args(["diagnose", "missing-diagnosis"]);
        if let Some(flag) = extra {
            command.arg(flag);
        }
        assert_failure(
            &command.output().expect("execute renzu"),
            "unknown run id: missing-diagnosis",
        );
    }
}

#[test]
fn version_flags_print_package_version() {
    for flag in ["--version", "-V"] {
        let output = renzu().arg(flag).output().expect("execute renzu");
        assert_eq!(output.status.code(), Some(0));
        assert!(
            String::from_utf8_lossy(&output.stderr).is_empty(),
            "unexpected stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("renzu 0.0.0"), "{flag}: {stdout}");
    }
}

#[test]
fn version_command_text_has_stable_markers() {
    let output = renzu().arg("version").output().expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    for marker in [
        "renzu 0.0.0",
        "report schema version: 1",
        "cli output schema version: 1",
        "config schema version: 1",
    ] {
        assert!(stdout.contains(marker), "text missing {marker:?}: {stdout}");
    }
    match renzu::BUILD_METADATA {
        Some(metadata) => assert!(
            stdout.contains(&format!("build metadata: {metadata}")),
            "text missing build metadata: {stdout}"
        ),
        None => assert!(
            !stdout.contains("build metadata:"),
            "unexpected build metadata: {stdout}"
        ),
    }
}

#[test]
fn version_command_json_has_stable_envelope() {
    let output = renzu()
        .args(["version", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid version JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["version"], "0.0.0");
    assert_eq!(value["report_schema_version"], 1);
    assert_eq!(value["config_schema_version"], 1);
    assert_eq!(value["cli_output_schema_version"], 1);
    match renzu::BUILD_METADATA {
        Some(metadata) => assert_eq!(value["build_metadata"], metadata),
        None => assert!(value["build_metadata"].is_null()),
    }
}

#[test]
fn version_command_works_with_invalid_config() {
    let dir = temp_config_dir();
    let config_path = dir.join("invalid.json");
    fs::write(&config_path, "{not json").expect("write invalid config");

    let output = renzu()
        .env("RENZU_CONFIG_FILE", &config_path)
        .arg("version")
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "version should not depend on config: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("renzu 0.0.0"),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn verify_subcommand_listed_in_help() {
    let output = renzu().arg("--help").output().expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("verify"),
        "help output missing verify subcommand: {stdout}"
    );
}

#[test]
fn verify_text_output_checks_fail_when_stack_down() {
    let output = renzu().arg("verify").output().expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(1),
        "verify should exit 1 when stack is down, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("renzu verify (target: local)\n"),
        "unexpected verify text output: {stdout}"
    );
    assert!(
        stdout.contains("[fail] stack_health:"),
        "stdout missing stack_health check: {stdout}"
    );
    assert!(
        output.stderr.is_empty(),
        "verify failure must not write to stderr: {:?}",
        output.stderr
    );
}

#[test]
fn verify_json_output_has_versioned_envelope() {
    let output = renzu()
        .args(["verify", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(1),
        "verify --json should exit 1 when stack is down, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "verify --json failure must not write to stderr: {:?}",
        output.stderr
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid verify JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    assert_eq!(value["ok"], false);
    let checks = value["checks"].as_array().expect("checks array");
    assert!(checks.len() >= 4, "expected at least 4 checks: {checks:?}");
    for check in checks {
        assert!(check["name"].is_string(), "check missing name: {check:?}");
        assert!(
            check["status"].is_string(),
            "check missing status: {check:?}"
        );
        assert!(
            check["detail"].is_string(),
            "check missing detail: {check:?}"
        );
        assert!(
            check["fix"].is_null() || check["fix"].is_string(),
            "check fix must be null or string: {check:?}"
        );
    }
}

#[test]
fn verify_non_local_target_exits_two() {
    let output = renzu()
        .env("RENZU_TARGET", "k8s")
        .arg("verify")
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(2),
        "verify with non-local target should exit 2, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("supports only the local target"),
        "stderr missing target guidance: {stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout must be empty on usage error: {:?}",
        output.stdout
    );
}

#[test]
fn output_invalid_value_exits_two() {
    let output = renzu()
        .args(["doctor", "--output", "bogus"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid --output value should exit 2, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "stdout must be empty on usage error: {:?}",
        output.stdout
    );
}

#[test]
fn output_text_overrides_json_flag() {
    let output = renzu()
        .args(["doctor", "--output", "text", "--json"])
        .output()
        .expect("execute renzu");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.is_empty(),
        "doctor --output text --json should print text: {stdout}"
    );
    assert!(
        stdout.contains("[ok]") || stdout.contains("[fail]"),
        "doctor text output missing check labels: {stdout}"
    );
    assert!(
        !stdout.trim_start().starts_with('{'),
        "doctor --output text must not emit JSON: {stdout}"
    );
}

#[test]
fn output_json_for_doctor() {
    let output = renzu()
        .args(["doctor", "--output", "json"])
        .output()
        .expect("execute renzu");
    assert!(
        output.stderr.is_empty(),
        "doctor --output json failure must not write to stderr: {:?}",
        output.stderr
    );
    assert!(
        !output.stdout.is_empty(),
        "doctor --output json should print a JSON envelope"
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid doctor JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    assert!(value["ok"].is_boolean());
    let checks = value["checks"].as_array().expect("checks array");
    assert!(!checks.is_empty(), "doctor checks must be non-empty");
}

#[test]
fn output_json_for_verify() {
    let output = renzu()
        .args(["verify", "--output", "json"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(1),
        "verify --output json should exit 1 (stack down), stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid verify JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    assert_eq!(value["ok"], false);
    let checks = value["checks"].as_array().expect("checks array");
    assert!(
        checks.len() >= 4,
        "verify checks must include stack_health, trace_reachability, log_trace_correlation, metrics_report_sanity: {checks:?}"
    );
}

#[test]
fn smoke_subcommand_listed_in_help() {
    let output = renzu().arg("--help").output().expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("smoke"),
        "help output missing smoke subcommand: {stdout}"
    );
}

#[test]
fn smoke_checks_fail_when_stack_down() {
    let output = renzu().arg("smoke").output().expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(1),
        "smoke should exit 1 when stack is down, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("renzu smoke (target: local)\n"),
        "unexpected smoke text output: {stdout}"
    );
    assert!(
        stdout.contains("[fail] stack_readiness:"),
        "stdout missing stack_readiness check: {stdout}"
    );
    assert!(
        output.stderr.is_empty(),
        "smoke failure must not write to stderr: {:?}",
        output.stderr
    );
}

#[test]
fn smoke_json_output_has_versioned_envelope() {
    let output = renzu()
        .args(["smoke", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(1),
        "smoke --json should exit 1 when stack is down, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "smoke --json failure must not write to stderr: {:?}",
        output.stderr
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid smoke JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    assert_eq!(value["ok"], false);
    let checks = value["checks"].as_array().expect("checks array");
    assert!(
        checks.len() >= 3,
        "smoke checks must include stack_readiness, traced_request, metric_proof: {checks:?}"
    );
    for check in checks {
        assert!(check["name"].is_string(), "check missing name: {check:?}");
        assert!(
            check["status"].is_string(),
            "check missing status: {check:?}"
        );
        assert!(
            check["detail"].is_string(),
            "check missing detail: {check:?}"
        );
        assert!(
            check["fix"].is_null() || check["fix"].is_string(),
            "check fix must be null or string: {check:?}"
        );
    }
}

#[test]
fn smoke_non_local_target_exits_two() {
    let output = renzu()
        .env("RENZU_TARGET", "k8s")
        .arg("smoke")
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(2),
        "smoke with non-local target should exit 2, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("supports only the local target"),
        "stderr missing target guidance: {stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout must be empty on usage error: {:?}",
        output.stdout
    );
}

#[test]
fn report_list_empty_dir() {
    let dir = temp_reports_dir();
    let output = renzu_with_reports(&dir)
        .args(["report", "list"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("no reports found"), "stdout: {stdout}");
}

#[test]
fn report_list_shows_saved_reports() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "baseline-100", "baseline", 100, 5, 10.0, 1);
    write_report_fixture(&dir, "db-latency-200", "db-latency", 200, 20, 5.0, 1);
    let output = renzu_with_reports(&dir)
        .args(["report", "list"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("baseline-100"), "stdout: {stdout}");
    assert!(stdout.contains("db-latency-200"), "stdout: {stdout}");
    assert!(stdout.contains("baseline"), "stdout: {stdout}");
    assert!(stdout.contains("db-latency"), "stdout: {stdout}");
}

#[test]
fn report_list_json_has_versioned_envelope() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "baseline-100", "baseline", 100, 5, 10.0, 1);
    let output = renzu_with_reports(&dir)
        .args(["report", "list", "--json"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout must be valid JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["target"], "local");
    let reports = value["reports"].as_array().expect("reports array");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0]["run_id"], "baseline-100");
    assert_eq!(reports[0]["scenario"], "baseline");
    assert!(reports[0]["file"].is_string());
    assert!(reports[0]["start_time"].is_string());
}

#[test]
fn report_list_scenario_filter() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "baseline-100", "baseline", 100, 5, 10.0, 1);
    write_report_fixture(&dir, "db-latency-200", "db-latency", 200, 20, 5.0, 1);
    let output = renzu_with_reports(&dir)
        .args(["report", "list", "--scenario", "baseline"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("baseline-100"), "stdout: {stdout}");
    assert!(!stdout.contains("db-latency-200"), "stdout: {stdout}");
}

#[test]
fn report_prune_dry_run_does_not_delete() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "baseline-100", "baseline", 100, 5, 10.0, 1);
    write_report_fixture(&dir, "db-latency-200", "db-latency", 200, 20, 5.0, 1);
    let output = renzu_with_reports(&dir)
        .args(["report", "prune", "--scenario", "baseline"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("would delete"), "stdout: {stdout}");
    assert!(dir.join("baseline-100.json").exists());
    assert!(dir.join("db-latency-200.json").exists());
}

#[test]
fn report_prune_force_deletes_matching() {
    let dir = temp_reports_dir();
    write_report_fixture(&dir, "baseline-100", "baseline", 100, 5, 10.0, 1);
    write_report_fixture(&dir, "db-latency-200", "db-latency", 200, 20, 5.0, 1);
    let output = renzu_with_reports(&dir)
        .args(["report", "prune", "--scenario", "baseline", "--force"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("deleted"), "stdout: {stdout}");
    assert!(!dir.join("baseline-100.json").exists());
    assert!(dir.join("db-latency-200.json").exists());
}

#[test]
fn report_prune_requires_filter() {
    let dir = temp_reports_dir();
    let output = renzu_with_reports(&dir)
        .args(["report", "prune", "--force"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("requires at least one of"),
        "stderr: {stderr}"
    );
}

#[test]
fn completions_bash_emits_script() {
    let output = renzu()
        .args(["completions", "bash"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("renzu"),
        "bash completions missing binary name: {stdout}"
    );
    assert!(
        stdout.contains("doctor") || stdout.contains("_renzu"),
        "bash completions missing command references: {stdout}"
    );
}

#[test]
fn completions_zsh_emits_script() {
    let output = renzu()
        .args(["completions", "zsh"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.is_empty(), "zsh completions stdout empty");
    assert!(
        stdout.contains("renzu") || stdout.contains("#compdef"),
        "zsh completions missing expected content: {stdout}"
    );
}

#[test]
fn completions_fish_emits_script() {
    let output = renzu()
        .args(["completions", "fish"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.is_empty(), "fish completions stdout empty");
    assert!(
        stdout.contains("renzu") || stdout.contains("complete"),
        "fish completions missing expected content: {stdout}"
    );
}

#[test]
fn completions_unknown_shell_exits_two() {
    let output = renzu()
        .args(["completions", "bogus"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(2),
        "invalid shell should exit 2, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "stdout must be empty on usage error: {:?}",
        output.stdout
    );
}

#[test]
fn init_creates_config_and_env() {
    let dir = temp_init_dir();
    let output = renzu_in_dir(&dir)
        .args(["init"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("created"), "stdout: {stdout}");
    assert!(stdout.contains("renzu.json"), "stdout: {stdout}");
    assert!(stdout.contains(".env"), "stdout: {stdout}");
    assert!(dir.join("renzu.json").exists(), "config file not created");
    assert!(dir.join(".env").exists(), "env file not created");
    let env_mode = dir
        .join(".env")
        .metadata()
        .expect("env metadata")
        .permissions()
        .mode();
    assert_eq!(env_mode & 0o777, 0o600, ".env must be mode 0600");
    let config_text = fs::read_to_string(dir.join("renzu.json")).expect("read config");
    let config: serde_json::Value =
        serde_json::from_str(&config_text).expect("config is valid JSON");
    assert_eq!(config["schema_version"], 1);
    assert_eq!(config["target"], "local");
    cleanup_init_dir(&dir);
}

#[test]
fn init_idempotent_skips_existing() {
    let dir = temp_init_dir();
    renzu_in_dir(&dir)
        .args(["init"])
        .output()
        .expect("execute renzu");
    let output = renzu_in_dir(&dir)
        .args(["init"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("already exists"),
        "second run should report existing files: {stdout}"
    );
    cleanup_init_dir(&dir);
}

#[test]
fn init_force_overwrites() {
    let dir = temp_init_dir();
    renzu_in_dir(&dir)
        .args(["init"])
        .output()
        .expect("execute renzu");
    // Pre-write different content, then force-overwrite
    fs::write(dir.join("renzu.json"), "old-config").expect("write old config");
    fs::write(dir.join(".env"), "old-env").expect("write old env");
    let output = renzu_in_dir(&dir)
        .args(["init", "--force"])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("created"), "stdout: {stdout}");
    let config_text = fs::read_to_string(dir.join("renzu.json")).expect("read config");
    assert_ne!(config_text, "old-config", "config should be overwritten");
    let env_text = fs::read_to_string(dir.join(".env")).expect("read env");
    assert_ne!(env_text, "old-env", "env should be overwritten");
    cleanup_init_dir(&dir);
}

#[test]
fn init_no_secrets_on_stdout() {
    let dir = temp_init_dir();
    let output = renzu_in_dir(&dir)
        .args(["init"])
        .output()
        .expect("execute renzu");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let env_text = fs::read_to_string(dir.join(".env")).expect("read env");
    // Extract generated secret values from .env and verify none appear on
    // stdout. Only values >= 16 chars are secrets (shorter values like
    // "renzu.json" are not secrets).
    for line in env_text.lines() {
        if let Some((_key, value)) = line.split_once('=') {
            let value = value.trim();
            if value.len() >= 16 {
                assert!(
                    !stdout.contains(value),
                    "secret value leaked to stdout: {value}"
                );
            }
        }
    }
    cleanup_init_dir(&dir);
}

#[test]
fn init_requires_writable_path() {
    let dir = temp_init_dir();
    let subdir = dir.join("a-directory");
    fs::create_dir_all(&subdir).expect("create subdir");
    let output = renzu_in_dir(&dir)
        .args(["init", "--out", subdir.to_str().expect("utf8 path")])
        .output()
        .expect("execute renzu");
    assert_eq!(
        output.status.code(),
        Some(2),
        "config path that is a directory should exit 2, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    cleanup_init_dir(&dir);
}

fn temp_init_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "renzu-init-cli-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn cleanup_init_dir(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}
