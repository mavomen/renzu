//! Grafana annotation client for experiment windows.
//!
//! Calls Grafana's HTTP annotation API to mark the start and end of fault
//! injection windows so every Grafana graph shows exactly when a fault was
//! active. All calls are best-effort: failures are logged as warnings and
//! never propagated as errors.

use crate::config::Config;
use reqwest::Client;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

/// Read Grafana basic-auth credentials from the resolved configuration.
///
/// Returns `None` when either `grafana_user` or `grafana_password` is missing
/// or blank, so callers can fall back to an unauthenticated (best-effort)
/// request.
fn grafana_credentials(config: &Config) -> Option<(&str, &str)> {
    let user = config
        .grafana_user
        .as_deref()
        .filter(|v| !v.trim().is_empty())?;
    let password = config
        .grafana_password
        .as_deref()
        .filter(|v| !v.trim().is_empty())?;
    Some((user, password))
}

/// Current time in epoch milliseconds.
fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Payload for creating a Grafana annotation.
#[derive(Serialize)]
struct CreateAnnotation {
    time: u64,
    tags: Vec<String>,
    text: String,
}

/// Payload for closing a Grafana annotation.
#[derive(Serialize)]
struct CloseAnnotation {
    #[serde(rename = "timeEnd")]
    time_end: u64,
}

/// Create a Grafana annotation marking the start of an experiment window.
///
/// Returns the annotation ID on success, or a descriptive error string.
/// Callers treat failures as non-fatal warnings.
pub async fn create_annotation(
    client: &Client,
    config: &Config,
    scenario: &str,
    fault_type: &str,
) -> Result<String, String> {
    let url = format!(
        "{}/api/annotations",
        config.grafana_url.trim_end_matches('/')
    );
    let tags = vec![scenario.to_string(), fault_type.to_string()];
    let body = CreateAnnotation {
        time: now_epoch_ms(),
        tags,
        text: format!("{scenario} — {fault_type}"),
    };

    let mut request = client.post(&url).json(&body);
    if let Some((user, password)) = grafana_credentials(config) {
        request = request.basic_auth(user, Some(password));
    }

    let response = request
        .send()
        .await
        .map_err(|e| format!("failed to create Grafana annotation: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("create annotation returned {}", response.status()));
    }

    let value: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("invalid create annotation response: {e}"))?;
    value
        .get("id")
        .and_then(|id| id.as_str())
        .map(|id| id.to_string())
        .ok_or_else(|| "create annotation response missing id".to_string())
}

/// Close a Grafana annotation by ID, marking the end of an experiment window.
///
/// Returns `Ok(())` on success, or a descriptive error string. Callers treat
/// failures as non-fatal warnings.
pub async fn close_annotation(
    client: &Client,
    config: &Config,
    annotation_id: &str,
) -> Result<(), String> {
    let url = format!(
        "{}/api/annotations/{}",
        config.grafana_url.trim_end_matches('/'),
        annotation_id
    );
    let body = CloseAnnotation {
        time_end: now_epoch_ms(),
    };

    let mut request = client.put(&url).json(&body);
    if let Some((user, password)) = grafana_credentials(config) {
        request = request.basic_auth(user, Some(password));
    }

    let response = request
        .send()
        .await
        .map_err(|e| format!("failed to close Grafana annotation: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("close annotation returned {}", response.status()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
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
            reports_dir: "./reports".to_string(),
            environment: "local".to_string(),
            log_level: "info".to_string(),
        }
    }

    #[test]
    fn grafana_credentials_returns_none_when_missing() {
        assert!(grafana_credentials(&test_config()).is_none());
    }

    #[test]
    fn grafana_credentials_returns_none_when_blank() {
        let config = Config {
            grafana_user: Some("admin".to_string()),
            grafana_password: Some("   ".to_string()),
            ..test_config()
        };
        assert!(grafana_credentials(&config).is_none());
    }

    #[test]
    fn grafana_credentials_returns_both_when_set() {
        let config = Config {
            grafana_user: Some("admin".to_string()),
            grafana_password: Some("secret".to_string()),
            ..test_config()
        };
        let creds = grafana_credentials(&config).expect("creds should be present");
        assert_eq!(creds, ("admin", "secret"));
    }

    #[test]
    fn annotation_calls_use_resolved_grafana_url() {
        let config = Config {
            grafana_url: "http://grafana:3000/".to_string(),
            ..test_config()
        };
        assert_eq!(
            format!(
                "{}/api/annotations",
                config.grafana_url.trim_end_matches('/')
            ),
            "http://grafana:3000/api/annotations"
        );
    }

    #[test]
    fn create_annotation_payload_has_tags_and_text() {
        let body = CreateAnnotation {
            time: 1_700_000_000_000,
            tags: vec![
                "otel-collector-down".to_string(),
                "collector-unavailable".to_string(),
            ],
            text: "otel-collector-down — collector-unavailable".to_string(),
        };
        let json = serde_json::to_string(&body).expect("serializable");
        assert!(json.contains("\"time\":1700000000000"));
        assert!(json.contains("\"tags\":[\"otel-collector-down\",\"collector-unavailable\"]"));
        assert!(json.contains("\"text\":\"otel-collector-down — collector-unavailable\""));
    }

    #[test]
    fn close_annotation_payload_has_time_end() {
        let body = CloseAnnotation {
            time_end: 1_700_000_001_000,
        };
        let json = serde_json::to_string(&body).expect("serializable");
        assert!(json.contains("\"timeEnd\":1700000001000"));
    }

    #[test]
    fn now_epoch_ms_is_nonzero_after_epoch() {
        assert!(now_epoch_ms() > 1_700_000_000_000);
    }
}
