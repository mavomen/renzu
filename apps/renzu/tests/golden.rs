//! Golden tests for stable CLI help, error, and report/compare output.
//!
//! Snapshots live in `tests/golden/` and are compared verbatim after
//! normalizing the per-test temporary directory path to `<DIR>`. Input reports
//! use fixed identifiers and timestamps so no other normalization is needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    let n = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("renzu-golden-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).expect("create golden test dir");
    dir
}

fn renzu(dir: &Path) -> Command {
    let bin = std::env::var("CARGO_BIN_EXE_renzu")
        .expect("CARGO_BIN_EXE_renzu is set by cargo for integration tests");
    let mut command = Command::new(bin);
    command.current_dir(dir);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("RENZU_") {
            command.env_remove(key);
        }
    }
    command
}

struct LatencyFixture {
    min_ms: f64,
    max_ms: f64,
    mean_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
}

fn write_report(
    dir: &Path,
    run_id: &str,
    scenario: &str,
    start_time: &str,
    latency: &LatencyFixture,
) {
    let json = format!(
        r#"{{
  "run_id": "{run_id}",
  "scenario": "{scenario}",
  "start_time": "{start_time}",
  "duration_secs": 10,
  "completion_status": "complete",
  "workload": {{"scenario": "{scenario}", "duration_secs": 10, "kind": "rate", "value": 20, "url": "http://127.0.0.1:8080/ready"}},
  "counts": {{"total": 100, "successful": 100, "failed": 0}},
  "latency": {{"count": 100, "min_ms": {min}, "max_ms": {max}, "mean_ms": {mean}, "p50_ms": {p50}, "p95_ms": {p95}, "p99_ms": {p99}}},
  "throughput_rps": 10.0,
  "telemetry_references": [],
  "warnings": [],
  "schema_version": 1
}}"#,
        min = latency.min_ms,
        max = latency.max_ms,
        mean = latency.mean_ms,
        p50 = latency.p50_ms,
        p95 = latency.p95_ms,
        p99 = latency.p99_ms,
    );
    fs::write(dir.join(format!("{run_id}.json")), json).expect("write report fixture");
}

fn fixture_dir() -> PathBuf {
    let dir = temp_dir();
    write_report(
        &dir,
        "baseline-golden",
        "baseline",
        "2026-01-01T00:00:00Z",
        &LatencyFixture {
            min_ms: 1.0,
            max_ms: 20.0,
            mean_ms: 5.0,
            p50_ms: 5.0,
            p95_ms: 12.0,
            p99_ms: 18.0,
        },
    );
    write_report(
        &dir,
        "db-latency-golden",
        "db-latency",
        "2026-01-01T00:01:00Z",
        &LatencyFixture {
            min_ms: 200.0,
            max_ms: 230.0,
            mean_ms: 212.0,
            p50_ms: 210.0,
            p95_ms: 222.0,
            p99_ms: 228.0,
        },
    );
    dir
}

fn normalize(text: &str, dir: &Path) -> String {
    text.replace(&dir.to_string_lossy().to_string(), "<DIR>")
}

fn assert_stream(golden: &str, actual: &str, stream: &str) {
    assert_eq!(
        actual, golden,
        "{stream} differs from golden snapshot\n--- expected ---\n{golden}--- actual ---\n{actual}"
    );
}

/// Assert exit code and both output streams against a golden snapshot.
fn assert_golden(golden: &str, output: &Output, expected_code: i32, dir: &Path, stream: &str) {
    assert_eq!(
        output.status.code(),
        Some(expected_code),
        "unexpected exit code; stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = normalize(&String::from_utf8_lossy(&output.stdout), dir);
    let stderr = normalize(&String::from_utf8_lossy(&output.stderr), dir);
    match stream {
        "stdout" => {
            assert_stream(golden, &stdout, "stdout");
            assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
        }
        "stderr" => {
            assert_stream(golden, &stderr, "stderr");
            assert!(stdout.is_empty(), "unexpected stdout: {stdout}");
        }
        other => panic!("unknown stream: {other}"),
    }
}

#[test]
fn help_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir).arg("--help").output().expect("run renzu");
    assert_golden(include_str!("golden/help.txt"), &output, 0, &dir, "stdout");
}

#[test]
fn report_help_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir)
        .args(["report", "--help"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/report-help.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn scenario_list_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir)
        .args(["scenario", "list"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/scenario-list.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn unknown_subcommand_error_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir).arg("bogus").output().expect("run renzu");
    assert_golden(
        include_str!("golden/unknown-subcommand.txt"),
        &output,
        2,
        &dir,
        "stderr",
    );
}

#[test]
fn invalid_arg_error_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir)
        .args(["up", "--bogus"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/invalid-arg.txt"),
        &output,
        2,
        &dir,
        "stderr",
    );
}

#[test]
fn invalid_output_flag_error_matches_golden() {
    let dir = temp_dir();
    let output = renzu(&dir)
        .args(["--output", "bogus", "status"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/invalid-output.txt"),
        &output,
        2,
        &dir,
        "stderr",
    );
}

#[test]
fn unknown_run_id_error_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .args(["report", "show", "does-not-exist"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/unknown-run-id.txt"),
        &output,
        1,
        &dir,
        "stderr",
    );
}

#[test]
fn missing_config_error_matches_golden() {
    let dir = temp_dir();
    let missing = dir.join("missing-renzu.json");
    let output = renzu(&dir)
        .arg("--config")
        .arg(&missing)
        .arg("status")
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/missing-config.txt"),
        &output,
        2,
        &dir,
        "stderr",
    );
}

#[test]
fn report_text_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .env("RENZU_REPORTS_DIR", &dir)
        .args(["report", "show", "baseline-golden"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/report-text.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn report_list_text_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .env("RENZU_REPORTS_DIR", &dir)
        .args(["report", "list"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/report-list-text.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn compare_text_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .env("RENZU_REPORTS_DIR", &dir)
        .args(["compare", "baseline-golden", "db-latency-golden"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/compare-text.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn compare_json_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .env("RENZU_REPORTS_DIR", &dir)
        .args(["compare", "--json", "baseline-golden", "db-latency-golden"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/compare-json.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}

#[test]
fn diagnose_text_matches_golden() {
    let dir = fixture_dir();
    let output = renzu(&dir)
        .env("RENZU_REPORTS_DIR", &dir)
        .args(["diagnose", "db-latency-golden"])
        .output()
        .expect("run renzu");
    assert_golden(
        include_str!("golden/diagnose-text.txt"),
        &output,
        0,
        &dir,
        "stdout",
    );
}
