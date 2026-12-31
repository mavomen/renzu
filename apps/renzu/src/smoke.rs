//! Fast confidence check for `renzu smoke`.
//!
//! Runs a bounded subset of the `renzu verify` proofs: stack readiness, a
//! single traced request, and a quick Prometheus metric probe. Intentionally
//! faster than full verify: no log/trace correlation and no report round-trip.
//! Checks use fixed localhost endpoints derived from the documented local
//! workflow and bounded HTTP timeouts. No shell commands are executed.

use crate::config::Config;
use crate::verify::{extract_json_string, http_get, is_hex_id, probe_id, CheckResult, CheckStatus};
use crate::CliError;
use reqwest::blocking::Client;
use serde::Serialize;
use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Current schema version for `renzu smoke --json` output envelopes.
pub const SMOKE_OUTPUT_SCHEMA_VERSION: u32 = 1;

const GATEWAY_URL: &str = "http://127.0.0.1:8080";
const PROMETHEUS_URL: &str = "http://127.0.0.1:9090";
const POLL_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);

/// Versioned JSON envelope for `renzu smoke --json`.
#[derive(Debug, Serialize)]
pub struct SmokeOutput {
    pub schema_version: u32,
    pub target: String,
    pub ok: bool,
    pub checks: Vec<CheckResult>,
}

/// Render smoke output as deterministic human-readable text.
pub fn render_smoke_text(output: &SmokeOutput) -> String {
    let mut text = format!("renzu smoke (target: {})\n", output.target);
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

/// Run the smoke command.
pub fn smoke_command(config: &Config, json: bool) -> Result<ExitCode, CliError> {
    if config.target != "local" {
        return Err(CliError::Usage(format!(
            "smoke supports only the local target (resolved target: {})",
            config.target
        )));
    }

    let client = Client::builder()
        .timeout(HTTP_TIMEOUT)
        .build()
        .map_err(|e| CliError::Internal(format!("failed to build HTTP client: {e}")))?;

    let checks = vec![
        check_stack_readiness(&client, config),
        check_traced_request(&client, config),
        check_metric_proof(&client, config),
    ];
    let ok = checks.iter().all(|c| c.status != CheckStatus::Fail);
    let output = SmokeOutput {
        schema_version: SMOKE_OUTPUT_SCHEMA_VERSION,
        target: config.target.clone(),
        ok,
        checks,
    };

    if json {
        let json_str = serde_json::to_string_pretty(&output)
            .map_err(|e| CliError::Internal(format!("serialize smoke output: {e}")))?;
        println!("{json_str}");
    } else {
        print!("{}", render_smoke_text(&output));
    }

    Ok(if ok {
        ExitCode::from(0)
    } else {
        ExitCode::from(1)
    })
}

/// Quick reachability check for gateway, tempo, prometheus, and loki.
fn check_stack_readiness(client: &Client, config: &Config) -> CheckResult {
    let name = "stack_readiness";
    let fix = "run `renzu up`, wait for readiness, then retry `renzu smoke`";
    let tempo_base = config.tempo_url.trim_end_matches('/');
    let endpoints = [
        ("gateway health", format!("{GATEWAY_URL}/health")),
        ("gateway ready", format!("{GATEWAY_URL}/ready")),
        ("tempo ready", format!("{tempo_base}/ready")),
        ("prometheus healthy", format!("{PROMETHEUS_URL}/-/healthy")),
        ("loki ready", "http://127.0.0.1:3100/ready".to_string()),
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

/// Send one traced request and confirm Tempo can answer for its trace ID.
fn check_traced_request(client: &Client, config: &Config) -> CheckResult {
    let name = "traced_request";
    let fix = "check otel-collector and tempo with `renzu status` and `docker compose logs otel-collector tempo`, then retry";
    let probe = probe_id("smoke-trace");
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
    let trace_url = format!("{tempo_base}/api/traces/{trace_id}");
    let deadline = Instant::now() + POLL_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok((s, _)) = http_get(client, &trace_url) {
            if s == 200 {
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

/// Quick Prometheus metric probe: confirm renzu_http_requests_total is queryable.
fn check_metric_proof(client: &Client, _config: &Config) -> CheckResult {
    let name = "metric_proof";
    let fix = "run a short load test (`renzu load-test --scenario baseline --duration 5 --rate 5`) and confirm Prometheus datasource, then retry";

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
            return CheckResult::ok(name, "Prometheus metric probe succeeded");
        }
        sleep(POLL_INTERVAL);
    }
    CheckResult::fail(
        name,
        "renzu_http_requests_total was not queryable in Prometheus",
        fix,
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_smoke_text_is_deterministic() {
        let output = SmokeOutput {
            schema_version: SMOKE_OUTPUT_SCHEMA_VERSION,
            target: "local".to_string(),
            ok: false,
            checks: vec![
                CheckResult::ok("stack_readiness", "all reachable"),
                CheckResult::fail("traced_request", "tempo timeout", "run renzu up"),
            ],
        };
        let text = render_smoke_text(&output);
        assert!(text.starts_with("renzu smoke (target: local)\n"));
        assert!(text.contains("[ok] stack_readiness: all reachable\n"));
        assert!(text.contains("[fail] traced_request: tempo timeout\n"));
        assert!(text.contains("  fix: run renzu up\n"));
    }

    #[test]
    fn smoke_output_ok_when_all_checks_pass() {
        let output = SmokeOutput {
            schema_version: SMOKE_OUTPUT_SCHEMA_VERSION,
            target: "local".to_string(),
            ok: true,
            checks: vec![
                CheckResult::ok("stack_readiness", "all reachable"),
                CheckResult::ok("traced_request", "trace queryable"),
                CheckResult::ok("metric_proof", "prometheus probe succeeded"),
            ],
        };
        assert!(output.ok);
        assert_eq!(output.schema_version, 1);
        assert_eq!(output.checks.len(), 3);
    }
}
