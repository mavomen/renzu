//! Experiment reports for `renzu load-test` and `renzu report`.
//!
//! Every load-test run produces a local JSON report keyed by a unique run ID,
//! written to the resolved `reports_dir` (`./reports` by default) so it can be
//! inspected without a running CLI process. Reports follow PRD §FR-07 and
//! ARCHITECTURE §3.6.

use crate::loadgen::{CompletionStatus, LoadTestResult, Workload};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Unique run identifier: `<scenario>-<epoch-ms>`.
pub fn generate_run_id(scenario: &str) -> String {
    let epoch_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{scenario}-{epoch_ms}")
}

/// Workload configuration recorded in a report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkloadReport {
    pub scenario: String,
    pub duration_secs: u64,
    pub kind: String,
    pub value: u64,
    pub url: String,
}

/// Request success/failure counts recorded in a report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountsReport {
    pub total: u64,
    pub successful: u64,
    pub failed: u64,
}

/// Latency statistics recorded in a report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatencyReport {
    pub count: usize,
    pub min_ms: f64,
    pub max_ms: f64,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
}

/// Current on-disk report schema version.
///
/// This value is written to [`RunReport::schema_version`] and is the only
/// version accepted by [`read_report`]. The CLI output schema version is
/// versioned independently in `crate::CLI_OUTPUT_SCHEMA_VERSION`.
pub const REPORT_SCHEMA_VERSION: u32 = 1;

/// Diagnostic report for a single experiment run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub run_id: String,
    pub scenario: String,
    pub start_time: String,
    pub duration_secs: u64,
    pub completion_status: CompletionStatus,
    pub workload: WorkloadReport,
    pub counts: CountsReport,
    pub latency: LatencyReport,
    pub throughput_rps: f64,
    pub telemetry_references: Vec<String>,
    pub warnings: Vec<String>,
    pub schema_version: u32,
    /// SLO compliance: availability met target (default 0.99).
    #[serde(default)]
    pub slo_availability_met: bool,
    /// SLO compliance: latency p95 met target (default 500ms).
    #[serde(default)]
    pub slo_latency_met: bool,
    /// Availability error-budget remaining (target − observed, default target 0.99).
    #[serde(default)]
    pub slo_availability_budget_remaining: f64,
    /// Latency error-budget remaining (target − observed, default target 500ms).
    #[serde(default)]
    pub slo_latency_budget_remaining: f64,
}

/// Current wall-clock time as an RFC 3339 UTC string (`2026-11-01T16:31:56Z`).
pub fn now_rfc3339() -> String {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let mut remaining = duration.as_secs();
    let sec = (remaining % 60) as u8;
    remaining /= 60;
    let min = (remaining % 60) as u8;
    remaining /= 60;
    let hour = (remaining % 24) as u8;
    let mut days = (remaining / 24) as u32;

    let mut year = 1970;
    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if days < days_in_year {
            break;
        }
        days -= days_in_year;
        year += 1;
    }
    let month = month_from_day_of_year(days, is_leap_year(year));
    let day = (days - day_of_year_start(month, is_leap_year(year)) + 1) as u8;

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn is_leap_year(year: u32) -> bool {
    year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400)
}

const CUMULATIVE_DAYS: [u32; 13] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365];

fn month_from_day_of_year(day_of_year: u32, leap: bool) -> u32 {
    let mut month = 1;
    let mut next = CUMULATIVE_DAYS[1];
    if leap && day_of_year > 59 {
        next += 1;
    }
    while month < 12 && day_of_year >= next {
        month += 1;
        next = CUMULATIVE_DAYS[month as usize];
        if leap && month > 2 {
            next += 1;
        }
    }
    month
}

/// First day-of-year (0-indexed) of the given month (1-indexed).
fn day_of_year_start(month: u32, leap: bool) -> u32 {
    let mut start = CUMULATIVE_DAYS[(month - 1) as usize];
    if leap && month > 2 {
        start += 1;
    }
    start
}

/// Build a [`RunReport`] from a completed load-test result.
pub fn build_report(
    run_id: &str,
    result: &LoadTestResult,
    completion_status: CompletionStatus,
    start_time: String,
) -> RunReport {
    let scenario = result.config.scenario.clone();
    let duration_secs = result.config.duration.as_secs();
    let workload = match &result.config.workload {
        Workload::Rate { rps } => WorkloadReport {
            scenario: scenario.clone(),
            duration_secs,
            kind: "rate".to_string(),
            value: *rps,
            url: result.config.url.clone(),
        },
        Workload::Concurrency { n } => WorkloadReport {
            scenario: scenario.clone(),
            duration_secs,
            kind: "concurrency".to_string(),
            value: *n,
            url: result.config.url.clone(),
        },
    };
    let counts = CountsReport {
        total: result.total,
        successful: result.successful,
        failed: result.failed,
    };
    let latency = LatencyReport {
        count: result.latency.count,
        min_ms: result.latency.min_ms,
        max_ms: result.latency.max_ms,
        mean_ms: result.latency.mean_ms,
        p50_ms: result.latency.p50_ms,
        p95_ms: result.latency.p95_ms,
        p99_ms: result.latency.p99_ms,
    };
    let mut warnings = Vec::new();
    if completion_status == CompletionStatus::Incomplete {
        warnings.push(
            "experiment marked incomplete: workload did not finish or fault cleanup failed"
                .to_string(),
        );
    }
    // Only warn about missing telemetry if no references were collected.
    if result.telemetry_references.is_empty() {
        warnings.push("missing telemetry: trace IDs are not collected in F-018".to_string());
    }
    // SLO compliance against default targets (0.99 availability, 500ms latency p95).
    let total = result.total;
    let insufficient_data = total == 0;
    let (slo_availability_met, slo_availability_budget_remaining) = if insufficient_data {
        (false, 0.0)
    } else {
        let availability = result.successful as f64 / total as f64;
        (availability >= 0.99, 0.99 - availability)
    };
    let (slo_latency_met, slo_latency_budget_remaining) = if insufficient_data {
        (false, 0.0)
    } else {
        (
            result.latency.p95_ms <= 500.0,
            500.0 - result.latency.p95_ms,
        )
    };
    RunReport {
        run_id: run_id.to_string(),
        scenario,
        start_time,
        duration_secs,
        completion_status,
        workload,
        counts,
        latency,
        throughput_rps: result.throughput_rps,
        telemetry_references: result.telemetry_references.clone(),
        warnings,
        schema_version: REPORT_SCHEMA_VERSION,
        slo_availability_met,
        slo_latency_met,
        slo_availability_budget_remaining,
        slo_latency_budget_remaining,
    }
}

/// Write a report as JSON to `<reports_dir>/<run-id>.json`.
///
/// Creates the reports directory if it does not exist.
///
/// # Errors
/// Returns an [`std::io::Error`] if the directory cannot be created or the
/// file cannot be written.
pub fn write_report(report: &RunReport, config: &crate::config::Config) -> std::io::Result<()> {
    let dir = Path::new(&config.reports_dir);
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.json", report.run_id));
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| std::io::Error::other(format!("serialize report: {e}")))?;
    fs::write(path, json)
}

/// Read a report from `<reports_dir>/<run-id>.json`.
///
/// Reports with a `schema_version` other than [`REPORT_SCHEMA_VERSION`] are
/// rejected with `InvalidData` and an actionable message.
///
/// # Errors
/// Returns an [`std::io::Error`] if the file does not exist, cannot be read or
/// parsed, or uses an unsupported schema version.
pub fn read_report(run_id: &str, config: &crate::config::Config) -> std::io::Result<RunReport> {
    let path = Path::new(&config.reports_dir).join(format!("{run_id}.json"));
    let json = fs::read_to_string(&path)?;
    let report: RunReport = serde_json::from_str(&json).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("parse report {path:?}: {e}"),
        )
    })?;
    validate_schema_version(&report, &path)?;
    Ok(report)
}

/// Reject reports whose schema version this CLI does not support.
fn validate_schema_version(report: &RunReport, path: &Path) -> std::io::Result<()> {
    if report.schema_version == REPORT_SCHEMA_VERSION {
        return Ok(());
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!(
            "unsupported report schema_version {} in {}: supported version is {}; \
             regenerate the report with this renzu CLI or upgrade renzu",
            report.schema_version,
            path.display(),
            REPORT_SCHEMA_VERSION
        ),
    ))
}

/// List all saved experiment reports in the resolved reports directory.
///
/// Reports are parsed from `<reports_dir>/<run-id>.json`. Unparseable or
/// corrupt files are skipped silently (listing is advisory). Results are
/// sorted by run ID for deterministic output.
pub fn list_reports(config: &crate::config::Config) -> Vec<RunReport> {
    let dir = Path::new(&config.reports_dir);
    let mut reports: Vec<RunReport> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(json) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(report) = serde_json::from_str::<RunReport>(&json) else {
                continue;
            };
            reports.push(report);
        }
    }
    reports.sort_by(|a, b| a.run_id.cmp(&b.run_id));
    reports
}

/// Parse a duration string like `7d`, `24h`, `60m`, `3600` into seconds.
///
/// A bare number is interpreted as seconds. Suffixes: `d` (days), `h` (hours),
/// `m` (minutes), `s` (seconds).
pub fn parse_duration(value: &str) -> Result<u64, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("duration must not be empty".to_string());
    }
    let (num_str, suffix) =
        if let Some((rest, suf)) = value.split_once(|c: char| !c.is_ascii_digit()) {
            (rest, suf)
        } else {
            (value, "")
        };
    let num: u64 = num_str
        .parse()
        .map_err(|_| format!("invalid duration value: {value}"))?;
    let seconds = match suffix {
        "" => num,
        "s" => num,
        "m" => num
            .checked_mul(60)
            .ok_or_else(|| format!("duration overflow: {value}"))?,
        "h" => num
            .checked_mul(3600)
            .ok_or_else(|| format!("duration overflow: {value}"))?,
        "d" => num
            .checked_mul(86400)
            .ok_or_else(|| format!("duration overflow: {value}"))?,
        other => return Err(format!("unsupported duration suffix: {other}")),
    };
    Ok(seconds)
}

/// Prune saved experiment reports matching the given filters.
///
/// When `force` is false, no files are removed; the returned second value is
/// the count that would be deleted. When `force` is true, matching files are
/// deleted and the returned first value is the count actually deleted.
/// `older_than_secs` filters reports whose embedded epoch-ms run ID is older
/// than the given seconds. `scenario` filters by scenario name. When both are
/// None, all reports match.
pub fn prune_reports(
    config: &crate::config::Config,
    scenario: Option<&str>,
    older_than_secs: Option<u64>,
    force: bool,
) -> std::io::Result<(usize, usize)> {
    let dir = Path::new(&config.reports_dir);
    if !dir.exists() {
        return Ok((0, 0));
    }
    let mut to_delete: Vec<std::path::PathBuf> = Vec::new();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let run_id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if let Some(s) = scenario {
                if !run_id.starts_with(&format!("{s}-")) {
                    continue;
                }
            }
            if let Some(older_secs) = older_than_secs {
                let epoch_ms: u64 = run_id
                    .rsplit_once('-')
                    .and_then(|(_, ms)| ms.parse::<u64>().ok())
                    .unwrap_or(0);
                if epoch_ms == 0 || now_ms.saturating_sub(epoch_ms) < older_secs * 1000 {
                    continue;
                }
            }
            to_delete.push(path);
        }
    }
    if !force {
        return Ok((0, to_delete.len()));
    }
    let mut deleted = 0usize;
    for path in to_delete {
        if fs::remove_file(&path).is_ok() {
            deleted += 1;
        }
    }
    Ok((deleted, 0))
}

/// Render a report as deterministic human-readable text.
///
/// Labels and their order are part of the v1 text output contract; values come
/// from the report itself.
pub fn render_text(report: &RunReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Report for run {}\n", report.run_id));
    out.push_str(&format!("  schema version:    {}\n", report.schema_version));
    out.push_str(&format!("  scenario:          {}\n", report.scenario));
    out.push_str(&format!(
        "  completion:        {:?}\n",
        report.completion_status
    ));
    out.push_str(&format!("  duration:          {}s\n", report.duration_secs));
    out.push_str(&format!(
        "  requests:          {} total, {} successful, {} failed\n",
        report.counts.total, report.counts.successful, report.counts.failed
    ));
    out.push_str(&format!(
        "  throughput:        {:.2} req/s\n",
        report.throughput_rps
    ));
    out.push_str(&format!(
        "  latency p50:       {:.2} ms\n",
        report.latency.p50_ms
    ));
    out.push_str(&format!(
        "  latency p95:       {:.2} ms\n",
        report.latency.p95_ms
    ));
    out.push_str(&format!(
        "  latency p99:       {:.2} ms\n",
        report.latency.p99_ms
    ));
    out.push_str(&format!(
        "  telemetry refs:    {}\n",
        report.telemetry_references.len()
    ));
    out.push_str(&format!("  warnings:          {}\n", report.warnings.len()));
    for warning in &report.warnings {
        out.push_str(&format!("    - {warning}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loadgen::{LatencyStats, LoadTestConfig, LoadTestResult, Workload};
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    };
    use std::time::Duration;

    static REPORT_TEST_COUNTER: AtomicU64 = AtomicU64::new(0);
    static REPORT_TEST_MUTEX: Mutex<()> = Mutex::new(());

    fn with_temp_reports_dir<F, R>(f: F) -> R
    where
        F: FnOnce(&crate::config::Config) -> R,
    {
        let _guard = REPORT_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
        let n = REPORT_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("renzu-report-test-{n}"));
        let _ = fs::create_dir_all(&dir);
        let config = crate::config::Config {
            compose_file: None,
            fault_api_token: None,
            fault_ttl_seconds: None,
            target: "local".to_string(),
            kustomize_dir: None,
            registry: "ghcr.io/mavomen".to_string(),
            tempo_url: "http://127.0.0.1:3200".to_string(),
            grafana_url: "http://127.0.0.1:3000".to_string(),
            grafana_user: None,
            grafana_password: None,
            reports_dir: dir.to_string_lossy().to_string(),
            environment: "local".to_string(),
            log_level: "info".to_string(),
        };
        let result = f(&config);
        let _ = fs::remove_dir_all(&dir);
        result
    }

    fn sample_config() -> LoadTestConfig {
        LoadTestConfig {
            scenario: "baseline".to_string(),
            duration: Duration::from_secs(10),
            workload: Workload::Rate { rps: 20 },
            url: "http://127.0.0.1:8080/health".to_string(),
        }
    }

    fn sample_result() -> LoadTestResult {
        LoadTestResult {
            config: sample_config(),
            run_id: String::new(),
            completion_status: CompletionStatus::Complete,
            total: 100,
            successful: 95,
            failed: 5,
            throughput_rps: 10.0,
            latency: LatencyStats {
                count: 100,
                min_ms: 1.0,
                max_ms: 50.0,
                mean_ms: 10.0,
                p50_ms: 9.0,
                p95_ms: 20.0,
                p99_ms: 40.0,
            },
            telemetry_references: Vec::new(),
        }
    }

    #[test]
    fn generate_run_id_format() {
        let id = generate_run_id("baseline");
        assert!(id.starts_with("baseline-"));
        assert!(id.split('-').next_back().unwrap().parse::<u128>().is_ok());
    }

    #[test]
    fn generate_run_id_unique_per_call() {
        let a = generate_run_id("baseline");
        std::thread::sleep(std::time::Duration::from_millis(10));
        let b = generate_run_id("baseline");
        assert_ne!(a, b);
    }

    #[test]
    fn build_report_matches_result() {
        let mut result = sample_result();
        // Simulate telemetry references being collected
        result.telemetry_references = vec![
            "http://127.0.0.1:3200/api/traces/abc123".to_string(),
            "http://127.0.0.1:3000/explore?orgId=1&left=[\"now-1h\",\"now\",\"Tempo\",{\"query\":\"traceID\",\"traceID\":\"abc123\"}]".to_string(),
        ];
        let report = build_report(
            "baseline-123",
            &result,
            CompletionStatus::Complete,
            "2026-01-01T00:00:00Z".to_string(),
        );
        assert_eq!(report.run_id, "baseline-123");
        assert_eq!(report.scenario, "baseline");
        assert_eq!(report.completion_status, CompletionStatus::Complete);
        assert_eq!(report.counts.total, 100);
        assert_eq!(report.counts.successful, 95);
        assert_eq!(report.counts.failed, 5);
        assert_eq!(report.workload.kind, "rate");
        assert_eq!(report.workload.value, 20);
        assert_eq!(report.latency.p95_ms, 20.0);
        assert_eq!(report.telemetry_references.len(), 2);
        assert!(report.telemetry_references[0].contains("/api/traces/abc123"));
        assert!(report.telemetry_references[1].contains("explore"));
        assert!(report
            .warnings
            .iter()
            .all(|w| !w.contains("missing telemetry")));
        assert_eq!(report.schema_version, 1);
    }

    #[test]
    fn build_report_incomplete_has_warning() {
        let mut result = sample_result();
        result.telemetry_references = Vec::new();
        let report = build_report(
            "baseline-123",
            &result,
            CompletionStatus::Incomplete,
            "2026-01-01T00:00:00Z".to_string(),
        );
        assert_eq!(report.completion_status, CompletionStatus::Incomplete);
        assert!(report.warnings.iter().any(|w| w.contains("incomplete")));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("missing telemetry")));
    }

    #[test]
    fn build_report_concurrency_workload() {
        let mut config = sample_config();
        config.workload = Workload::Concurrency { n: 8 };
        let result = LoadTestResult {
            config,
            run_id: String::new(),
            completion_status: CompletionStatus::Complete,
            total: 50,
            successful: 50,
            failed: 0,
            throughput_rps: 5.0,
            latency: LatencyStats {
                count: 50,
                min_ms: 2.0,
                max_ms: 30.0,
                mean_ms: 12.0,
                p50_ms: 11.0,
                p95_ms: 25.0,
                p99_ms: 28.0,
            },
            telemetry_references: Vec::new(),
        };
        let report = build_report(
            "conc-1",
            &result,
            CompletionStatus::Complete,
            "t".to_string(),
        );
        assert_eq!(report.workload.kind, "concurrency");
        assert_eq!(report.workload.value, 8);
        assert_eq!(report.counts.total, 50);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("missing telemetry")));
    }

    #[test]
    fn round_trip_uses_temp_dir() {
        with_temp_reports_dir(|config| {
            let mut result = sample_result();
            result.telemetry_references = vec!["http://127.0.0.1:3200/api/traces/xyz".to_string()];
            let report = build_report(
                "rt-1",
                &result,
                CompletionStatus::Complete,
                "2026-01-01T00:00:00Z".to_string(),
            );
            write_report(&report, config).expect("write report");
            let read_back = read_report("rt-1", config).expect("read report");
            assert_eq!(read_back.run_id, report.run_id);
            assert_eq!(read_back.scenario, report.scenario);
            assert_eq!(read_back.completion_status, report.completion_status);
            assert_eq!(read_back.schema_version, report.schema_version);
            assert_eq!(read_back.telemetry_references, report.telemetry_references);
        });
    }

    #[test]
    fn read_unknown_run_id_errors() {
        with_temp_reports_dir(|config| {
            let err = read_report("does-not-exist", config).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        });
    }

    #[test]
    fn report_schema_version_is_public_v1() {
        assert_eq!(REPORT_SCHEMA_VERSION, 1);
    }

    #[test]
    fn read_report_rejects_unsupported_schema_version() {
        with_temp_reports_dir(|config| {
            let report = build_report(
                "bad-version",
                &sample_result(),
                CompletionStatus::Complete,
                "2026-01-01T00:00:00Z".to_string(),
            );
            let mut value = serde_json::to_value(&report).expect("serialize report");
            value["schema_version"] = serde_json::json!(2);
            fs::write(
                std::path::Path::new(&config.reports_dir).join("bad-version.json"),
                serde_json::to_string_pretty(&value).expect("serialize json"),
            )
            .expect("write report");

            let err = read_report("bad-version", config).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
            let message = err.to_string();
            assert!(
                message.contains("unsupported report schema_version 2"),
                "{message}"
            );
            assert!(message.contains("supported version is 1"), "{message}");
            assert!(message.contains("upgrade renzu"), "{message}");
        });
    }

    #[test]
    fn read_report_rejects_corrupt_json() {
        with_temp_reports_dir(|config| {
            fs::write(
                std::path::Path::new(&config.reports_dir).join("corrupt.json"),
                "{not json",
            )
            .expect("write report");
            let err = read_report("corrupt", config).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
            assert!(
                err.to_string().contains("parse report"),
                "{}",
                err.to_string()
            );
        });
    }

    #[test]
    fn render_text_has_stable_keys() {
        let report = build_report(
            "text-run",
            &sample_result(),
            CompletionStatus::Complete,
            "2026-01-01T00:00:00Z".to_string(),
        );
        let text = render_text(&report);
        for marker in [
            "Report for run text-run",
            "schema version:    1",
            "scenario:          baseline",
            "completion:        Complete",
            "requests:          100 total, 95 successful, 5 failed",
            "throughput:        10.00 req/s",
            "latency p95:       20.00 ms",
            "telemetry refs:    0",
            "warnings:          1",
            "missing telemetry",
        ] {
            assert!(text.contains(marker), "text missing {marker:?}: {text}");
        }
    }

    fn example_reports_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/reports")
    }

    #[test]
    fn checked_in_report_fixtures_are_schema_v1_and_readable() {
        let fixtures = [
            (
                "baseline-complete.v1.json",
                "baseline-1700000000000",
                "baseline",
                CompletionStatus::Complete,
            ),
            (
                "db-latency-complete.v1.json",
                "db-latency-1700000030000",
                "db-latency",
                CompletionStatus::Complete,
            ),
            (
                "interrupted-incomplete.v1.json",
                "db-latency-1700000060000",
                "db-latency",
                CompletionStatus::Incomplete,
            ),
        ];

        for (file, run_id, scenario, expected_status) in fixtures {
            let path = example_reports_dir().join(file);
            let json = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read fixture {}: {e}", path.display()));
            let report: RunReport = serde_json::from_str(&json)
                .unwrap_or_else(|e| panic!("parse fixture {}: {e}", path.display()));

            assert_eq!(report.schema_version, REPORT_SCHEMA_VERSION, "{file}");
            assert_eq!(report.run_id, run_id, "{file}");
            assert_eq!(report.scenario, scenario, "{file}");
            assert_eq!(report.completion_status, expected_status, "{file}");
            assert!(!report.start_time.is_empty(), "{file}");
            assert!(report.duration_secs > 0, "{file}");
            assert!(!report.workload.url.is_empty(), "{file}");

            if expected_status == CompletionStatus::Incomplete {
                assert!(
                    !report.warnings.is_empty(),
                    "{file}: incomplete fixture must carry warnings"
                );
            }

            // The real reader must accept the file when named <run_id>.json.
            with_temp_reports_dir(|config| {
                fs::write(
                    std::path::Path::new(&config.reports_dir).join(format!("{run_id}.json")),
                    &json,
                )
                .expect("copy fixture into temp reports dir");
                let read_back =
                    read_report(run_id, config).unwrap_or_else(|e| panic!("read {file}: {e}"));
                assert_eq!(read_back.schema_version, REPORT_SCHEMA_VERSION, "{file}");
                assert_eq!(read_back.run_id, run_id, "{file}");
                assert_eq!(read_back.completion_status, expected_status, "{file}");
            });

            let text = render_text(&report);
            assert!(text.contains(run_id), "{file}: text missing run id");
            assert!(
                text.contains("schema version:    1"),
                "{file}: text missing schema version"
            );
        }
    }

    #[test]
    fn checked_in_report_fixtures_are_anonymized() {
        let dir = example_reports_dir();
        for entry in fs::read_dir(&dir).expect("read examples/reports dir") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let lower = fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
                .to_lowercase();
            for forbidden in [
                "password",
                "secret",
                "token",
                "bearer ",
                "authorization",
                "/home/",
                "/mnt/",
                "@",
            ] {
                assert!(
                    !lower.contains(forbidden),
                    "fixture {} contains forbidden marker {forbidden:?}",
                    path.display()
                );
            }
            // Only loopback/local-default URLs are expected.
            assert!(
                !lower.contains("http://") || lower.contains("http://127.0.0.1"),
                "fixture {} contains non-loopback http URL",
                path.display()
            );
            assert!(
                !lower.contains("https://"),
                "fixture {} contains https URL (unexpected for synthetic local fixture)",
                path.display()
            );
        }
    }
}
