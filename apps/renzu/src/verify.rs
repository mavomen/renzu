//! End-to-end observability proofs for `renzu verify`.
//!
//! Runs the core local-stack proofs as one command: stack health, trace
//! reachability, log/trace correlation, and metrics/report sanity. Checks use
//! fixed localhost endpoints derived from the documented local workflow and
//! bounded HTTP timeouts. No shell commands are executed.

use crate::config::Config;
use crate::report::{self, CountsReport, LatencyReport, RunReport, WorkloadReport};
use crate::CliError;
use reqwest::blocking::Client;
use serde::Serialize;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Current schema version for `renzu verify --json` output envelopes.
pub const VERIFY_OUTPUT_SCHEMA_VERSION: u32 = 1;

const GATEWAY_URL: &str = "http://127.0.0.1:8080";
const PROMETHEUS_URL: &str = "http://127.0.0.1:9090";
const LOKI_URL: &str = "http://127.0.0.1:3100";
const POLL_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_secs(2);
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    pub fix: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VerifyOutput {
    pub schema_version: u32,
    pub target: String,
    pub ok: bool,
    pub checks: Vec<CheckResult>,
}

impl CheckResult {
    pub(crate) fn ok(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: CheckStatus::Ok,
            detail: detail.into(),
            fix: None,
        }
    }

    pub(crate) fn fail(
        name: impl Into<String>,
        detail: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            status: CheckStatus::Fail,
            detail: detail.into(),
            fix: Some(fix.into()),
        }
    }
}

pub fn render_verify_text(output: &VerifyOutput) -> String {
    let mut text = format!("renzu verify (target: {})\n", output.target);
    for check in &output.checks {
        let label = match check.status {
            CheckStatus::Ok => "ok",
            CheckStatus::Fail => "fail",
        };
        text.push_str(&format!("[{label}] {}: {}\n", check.name, check.detail));
        if let Some(fix) = &check.fix {
            text.push_str(&format!("  fix: {fix}\n"));
        }
    }
    text
}

pub fn verify_command(config: &Config, json: bool) -> Result<ExitCode, CliError> {
    if config.target != "local" {
        return Err(CliError::Usage(format!(
            "verify supports only the local target (resolved target: {})",
            config.target
        )));
    }

    let client = Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| CliError::Internal(format!("failed to build HTTP client: {e}")))?;

    let checks = vec![
        check_stack_health(&client, config),
        check_trace_reachability(&client, config),
        check_log_trace_correlation(&client, config),
        check_metrics_report_sanity(&client, config),
    ];
    let ok = checks.iter().all(|c| c.status != CheckStatus::Fail);
    let output = VerifyOutput {
        schema_version: VERIFY_OUTPUT_SCHEMA_VERSION,
        target: config.target.clone(),
        ok,
        checks,
    };

    if json {
        let json = serde_json::to_string_pretty(&output)
            .map_err(|e| CliError::Internal(format!("serialize verify output: {e}")))?;
        println!("{json}");
    } else {
        print!("{}", render_verify_text(&output));
    }

    Ok(if ok {
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    })
}

fn check_stack_health(client: &Client, config: &Config) -> CheckResult {
    let name = "stack_health";
    let fix = "run `renzu up`, wait for readiness, then retry `renzu verify`";
    let endpoints = [
        ("gateway health", format!("{GATEWAY_URL}/health")),
        ("gateway ready", format!("{GATEWAY_URL}/ready")),
        (
            "tempo ready",
            format!("{}/ready", config.tempo_url.trim_end_matches('/')),
        ),
        ("prometheus healthy", format!("{PROMETHEUS_URL}/-/healthy")),
        ("loki ready", format!("{LOKI_URL}/ready")),
    ];
    for (label, url) in endpoints {
        match client.get(&url).send() {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) => {
                return CheckResult::fail(
                    name,
                    format!("{label} returned HTTP {} ({url})", resp.status()),
                    fix,
                );
            }
            Err(err) => {
                return CheckResult::fail(name, format!("{label} unreachable: {err}"), fix);
            }
        }
    }
    CheckResult::ok(name, "gateway, tempo, prometheus, and loki are reachable")
}
fn check_trace_reachability(client: &Client, config: &Config) -> CheckResult {
    let name = "trace_reachability";
    let fix = "check otel-collector and tempo with `renzu status` and `docker compose logs otel-collector tempo`, then retry";
    let probe = probe_id("verify-trace");
    let url = format!("{GATEWAY_URL}/order/{probe}");
    let (status, body) = match http_get(client, &url) {
        Ok(v) => v,
        Err(err) => return CheckResult::fail(name, err, fix),
    };
    if status != 200 {
        return CheckResult::fail(
            name,
            format!("gateway returned HTTP {status} for /order/{probe}"),
            fix,
        );
    }
    let trace_id = match extract_json_string(&body, "trace_id") {
        Some(id) if is_hex_id(&id, 32) => id,
        _ => {
            return CheckResult::fail(
                name,
                "gateway response did not include a valid 32-char trace_id",
                fix,
            )
        }
    };

    let tempo_base = config.tempo_url.trim_end_matches('/');
    let deadline = Instant::now() + POLL_TIMEOUT;
    while Instant::now() < deadline {
        let trace_url = format!("{tempo_base}/api/traces/{trace_id}");
        if let Ok((status, body)) = http_get(client, &trace_url) {
            if status == 200 && body.contains("\"batches\"") && trace_has_span(&body) {
                return CheckResult::ok(name, format!("trace {trace_id} is queryable in Tempo"));
            }
        }
        sleep(POLL_INTERVAL);
    }
    CheckResult::fail(
        name,
        format!(
            "trace {trace_id} was not queryable in Tempo within {}s",
            POLL_TIMEOUT.as_secs()
        ),
        fix,
    )
}

fn trace_has_span(body: &str) -> bool {
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return false,
    };
    for batch in value
        .get("batches")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        for scope in batch
            .get("scopeSpans")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            for span in scope
                .get("spans")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                let name = span.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let kind = span.get("kind");
                let start = parse_u64_json(span.get("startTimeUnixNano"));
                let end = parse_u64_json(span.get("endTimeUnixNano"));
                if !name.is_empty() && kind.is_some() && end > start {
                    return true;
                }
            }
        }
    }
    false
}

fn parse_u64_json(value: Option<&serde_json::Value>) -> u64 {
    match value {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}
fn check_log_trace_correlation(client: &Client, config: &Config) -> CheckResult {
    let name = "log_trace_correlation";
    let fix = "check promtail/loki/collector logs and confirm trace IDs appear in gateway logs, then retry";
    let probe = probe_id("verify-correlation");
    let order_url = format!("{GATEWAY_URL}/order/{probe}");
    let (status, body) = match http_get(client, &order_url) {
        Ok(v) => v,
        Err(err) => return CheckResult::fail(name, err, fix),
    };
    if status != 200 {
        return CheckResult::fail(
            name,
            format!("gateway returned HTTP {status} for /order/{probe}"),
            fix,
        );
    }
    let expected_trace = match extract_json_string(&body, "trace_id") {
        Some(id) if is_hex_id(&id, 32) => id,
        _ => {
            return CheckResult::fail(
                name,
                "gateway response did not include a valid 32-char trace_id",
                fix,
            )
        }
    };

    let deadline = Instant::now() + POLL_TIMEOUT;
    while Instant::now() < deadline {
        let query = format!("{{service_name=~\".+\"}} |= \"{probe}\"");
        let loki_url = format!("{LOKI_URL}/loki/api/v1/query");
        let resp = client
            .get(&loki_url)
            .query(&[("query", query.as_str()), ("limit", "50")])
            .send();
        let loki_body = match resp {
            Ok(r) if r.status().is_success() => r.text().unwrap_or_default(),
            _ => {
                sleep(POLL_INTERVAL);
                continue;
            }
        };
        if let Some(trace_id) = extract_loki_trace_id(&loki_body, &probe) {
            if trace_id != expected_trace {
                sleep(POLL_INTERVAL);
                continue;
            }
            let tempo_url = format!(
                "{}/api/traces/{trace_id}",
                config.tempo_url.trim_end_matches('/')
            );
            let (t_status, t_body) = match http_get(client, &tempo_url) {
                Ok(v) => v,
                Err(_) => {
                    sleep(POLL_INTERVAL);
                    continue;
                }
            };
            if t_status == 200 && trace_has_gateway_orders_parent(&t_body, &trace_id, &probe) {
                return CheckResult::ok(
                    name,
                    format!("Loki log and Tempo trace correlate for {trace_id}"),
                );
            }
        }
        sleep(POLL_INTERVAL);
    }
    CheckResult::fail(
        name,
        format!(
            "log/trace correlation proof did not complete within {}s",
            POLL_TIMEOUT.as_secs()
        ),
        fix,
    )
}

fn extract_loki_trace_id(body: &str, probe: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let results = value.get("data")?.get("result")?.as_array()?;
    for stream in results {
        for entry in stream.get("values")?.as_array()? {
            let line = entry.get(1)?.as_str()?;
            if !line.contains(probe) || !line.contains("order lookup requested") {
                continue;
            }
            let record: serde_json::Value = serde_json::from_str(line).ok()?;
            let trace_id = record.get("traceid")?.as_str()?;
            if is_hex_id(trace_id, 32) {
                return Some(trace_id.to_string());
            }
        }
    }
    None
}

fn trace_has_gateway_orders_parent(body: &str, expected_trace_id: &str, probe: &str) -> bool {
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let mut gateway_span_id: Option<String> = None;
    let mut orders_parent_id: Option<String> = None;
    let route = format!("/order/{probe}");
    for batch in value
        .get("batches")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        let resource_service = batch
            .get("resource")
            .and_then(|r| r.get("attributes"))
            .and_then(|a| a.as_array())
            .and_then(|attrs| {
                attrs.iter().find_map(|a| {
                    if a.get("key")?.as_str()? == "service.name" {
                        attr_string(a.get("value")?)
                    } else {
                        None
                    }
                })
            });
        for scope in batch
            .get("scopeSpans")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let scope_name = scope
                .get("scope")
                .and_then(|s| s.get("name"))
                .and_then(|n| n.as_str());
            let service = resource_service
                .clone()
                .or_else(|| scope_name.map(str::to_string))
                .unwrap_or_default();
            for span in scope
                .get("spans")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                let trace_id = span.get("traceId").and_then(|v| v.as_str()).unwrap_or("");
                let trace_id = normalize_otlp_id(trace_id);
                if trace_id != expected_trace_id {
                    continue;
                }
                let span_name = span.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if span_name != "http.request" {
                    continue;
                }
                let attrs = span
                    .get("attributes")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let mut span_route = String::new();
                for attr in &attrs {
                    if attr.get("key").and_then(|k| k.as_str()) == Some("route") {
                        if let Some(v) = attr.get("value").and_then(attr_string) {
                            span_route = v;
                        }
                    }
                }
                if span_route != route {
                    continue;
                }
                let span_id =
                    normalize_otlp_id(span.get("spanId").and_then(|v| v.as_str()).unwrap_or(""));
                let parent = normalize_otlp_id(
                    span.get("parentSpanId")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                );
                if service == "gateway" {
                    gateway_span_id = Some(span_id);
                } else if service == "orders" {
                    orders_parent_id = Some(parent);
                }
            }
        }
    }
    match (gateway_span_id, orders_parent_id) {
        (Some(gw), Some(parent)) => !gw.is_empty() && gw == parent,
        _ => false,
    }
}

fn attr_string(value: &serde_json::Value) -> Option<String> {
    let obj = value.as_object()?;
    for key in ["stringValue", "intValue", "doubleValue", "boolValue"] {
        if let Some(v) = obj.get(key) {
            return Some(match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            });
        }
    }
    None
}

fn normalize_otlp_id(value: &str) -> String {
    let raw = value.trim();
    if raw.is_empty() {
        return String::new();
    }
    if is_hex_id(raw, 16) || is_hex_id(raw, 32) {
        return raw.to_ascii_lowercase();
    }
    // Tempo OTLP JSON may encode IDs as base64.
    if let Some(decoded) = decode_base64_std(raw) {
        if decoded.len() == 8 || decoded.len() == 16 {
            return decoded.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    raw.to_ascii_lowercase()
}
fn check_metrics_report_sanity(client: &Client, config: &Config) -> CheckResult {
    let name = "metrics_report_sanity";
    let fix = "run a short load test (`renzu load-test --scenario baseline --duration 5 --rate 5`) and confirm Prometheus/Grafana datasources, then retry";

    let probe = probe_id("verify-metrics");
    for i in 0..3 {
        let _ = http_get(client, &format!("{GATEWAY_URL}/health"));
        let _ = http_get(client, &format!("{GATEWAY_URL}/order/{probe}-{i}"));
    }

    let metric_ok = wait_for_metric(client, &probe);
    if !metric_ok {
        return CheckResult::fail(
            name,
            "renzu_http_requests_total was not queryable in Prometheus",
            fix,
        );
    }

    let run_id = format!(
        "verify-metrics-{}",
        report::now_rfc3339().replace([':', '-', 'T', 'Z'], "")
    );
    let run_report = RunReport {
        run_id: run_id.clone(),
        scenario: "verify".to_string(),
        start_time: report::now_rfc3339(),
        duration_secs: 0,
        completion_status: crate::loadgen::CompletionStatus::Complete,
        workload: WorkloadReport {
            scenario: "verify".to_string(),
            duration_secs: 0,
            kind: "synthetic".to_string(),
            value: 0,
            url: format!("{GATEWAY_URL}/health"),
        },
        counts: CountsReport {
            total: 1,
            successful: 1,
            failed: 0,
        },
        latency: LatencyReport {
            count: 1,
            min_ms: 1.0,
            max_ms: 1.0,
            mean_ms: 1.0,
            p50_ms: 1.0,
            p95_ms: 1.0,
            p99_ms: 1.0,
        },
        throughput_rps: 1.0,
        telemetry_references: vec![format!(
            "{}/api/traces/00000000000000000000000000000000",
            config.tempo_url.trim_end_matches('/')
        )],
        warnings: vec![],
        schema_version: report::REPORT_SCHEMA_VERSION,
        slo_availability_met: true,
        slo_latency_met: true,
        slo_availability_budget_remaining: 0.0,
        slo_latency_budget_remaining: 0.0,
    };

    let reports_dir = config.reports_dir.clone();
    let mut config_for_write = config.clone();
    config_for_write.reports_dir = reports_dir;
    if let Err(err) = report::write_report(&run_report, &config_for_write) {
        return CheckResult::fail(
            name,
            format!("failed to write synthetic report: {err}"),
            "set RENZU_REPORTS_DIR to a writable directory and retry",
        );
    }
    let read_back = match report::read_report(&run_id, &config_for_write) {
        Ok(r) => r,
        Err(err) => {
            return CheckResult::fail(name, format!("failed to read report back: {err}"), fix);
        }
    };
    // Clean up the synthetic report.
    let path = std::path::Path::new(&config_for_write.reports_dir).join(format!("{run_id}.json"));
    let _ = std::fs::remove_file(path);

    if read_back.schema_version != report::REPORT_SCHEMA_VERSION {
        return CheckResult::fail(
            name,
            format!(
                "report schema version mismatch: {}",
                read_back.schema_version
            ),
            fix,
        );
    }

    CheckResult::ok(
        name,
        "Prometheus query succeeded and schema-v1 report round-trip passed",
    )
}

fn wait_for_metric(client: &Client, _probe: &str) -> bool {
    let deadline = Instant::now() + POLL_TIMEOUT;
    while Instant::now() < deadline {
        let resp = client
            .get(format!("{PROMETHEUS_URL}/api/v1/query"))
            .query(&[("query", "{__name__=~\"renzu_http_requests_total.*\"}")])
            .send();
        let body = match resp {
            Ok(r) if r.status().is_success() => r.text().unwrap_or_default(),
            _ => {
                sleep(POLL_INTERVAL);
                continue;
            }
        };
        if prometheus_has_positive_result(&body) {
            return true;
        }
        sleep(POLL_INTERVAL);
    }
    false
}

fn prometheus_has_positive_result(body: &str) -> bool {
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return false,
    };
    if value.get("status").and_then(|v| v.as_str()) != Some("success") {
        return false;
    }
    let Some(results) = value
        .get("data")
        .and_then(|d| d.get("result"))
        .and_then(|r| r.as_array())
    else {
        return false;
    };
    for item in results {
        let name = item
            .get("metric")
            .and_then(|m| m.get("__name__"))
            .and_then(|n| n.as_str())
            .unwrap_or("");
        if !name.starts_with("renzu_http_requests_total") {
            continue;
        }
        let count = item
            .get("value")
            .and_then(|v| v.as_array())
            .and_then(|a| a.get(1))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        if count > 0.0 {
            return true;
        }
    }
    false
}

pub(crate) fn http_get(client: &Client, url: &str) -> Result<(u16, String), String> {
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("request failed for {url}: {e}"))?;
    let status = resp.status().as_u16();
    let body = resp
        .text()
        .map_err(|e| format!("failed reading response from {url}: {e}"))?;
    Ok((status, body))
}

pub(crate) fn probe_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{}-{nanos}", std::process::id())
}

pub(crate) fn extract_json_string(body: &str, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value.get(key)?.as_str().map(str::to_string)
}

pub(crate) fn is_hex_id(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn decode_base64_std(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|b| !b"\\r\\n \\t".contains(b))
        .collect();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let mut i = 0;
    while i < bytes.len() {
        let chunk = &bytes[i..i + 4];
        let mut vals = [0u8; 4];
        let mut pad = 0usize;
        for (j, &b) in chunk.iter().enumerate() {
            if b == b'=' {
                if j < 2 {
                    return None;
                }
                pad += 1;
                vals[j] = 0;
            } else if pad > 0 {
                return None;
            } else {
                vals[j] = val(b)?;
            }
        }
        let n = ((vals[0] as u32) << 18)
            | ((vals[1] as u32) << 12)
            | ((vals[2] as u32) << 6)
            | (vals[3] as u32);
        out.push(((n >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((n & 0xff) as u8);
        }
        i += 4;
    }
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_verify_text_is_deterministic() {
        let output = VerifyOutput {
            schema_version: VERIFY_OUTPUT_SCHEMA_VERSION,
            target: "local".to_string(),
            ok: false,
            checks: vec![
                CheckResult::ok("stack_health", "all reachable"),
                CheckResult::fail("trace_reachability", "tempo timeout", "run renzu up"),
            ],
        };
        let text = render_verify_text(&output);
        assert!(text.starts_with("renzu verify (target: local)\n"));
        assert!(text.contains("[ok] stack_health: all reachable\n"));
        assert!(text.contains("[fail] trace_reachability: tempo timeout\n"));
        assert!(text.contains("  fix: run renzu up\n"));
    }

    #[test]
    fn prometheus_result_requires_positive_request_counter() {
        let body = r#"{"status":"success","data":{"result":[{"metric":{"__name__":"renzu_http_requests_total"},"value":[1,"3"]}]}}"#;
        assert!(prometheus_has_positive_result(body));
        let empty = r#"{"status":"success","data":{"result":[]}}"#;
        assert!(!prometheus_has_positive_result(empty));
    }

    #[test]
    fn loki_trace_id_extracts_matching_probe() {
        let body = r#"{"data":{"result":[{"values":[["1","{\"message\":\"order lookup requested\",\"traceid\":\"0123456789abcdef0123456789abcdef\"}"]]}]}}"#;
        let id = extract_loki_trace_id(body, "order lookup requested");
        assert_eq!(id.as_deref(), Some("0123456789abcdef0123456789abcdef"));
    }
}
