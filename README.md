# Renzu Observability

[![CI](https://github.com/mavomen/renzu/actions/workflows/ci.yml/badge.svg)](https://github.com/mavomen/renzu/actions/workflows/ci.yml)

Renzu is a local-first observability laboratory for reproducing and investigating
failures in a small distributed system. Two Rust/Axum services emit OpenTelemetry
traces, metrics, and logs through a Collector into Tempo, Prometheus, and Loki.
A `renzu` CLI drives scenarios, load tests, reports, and the local environment.

This is an MVP at `v0.0.0`. It is a development lab, not a production monitoring
platform. There are no releases or published images.

## Governance

- [docs/LIMITATIONS.md](docs/LIMITATIONS.md) — what Renzu does not do
- [docs/competitive-positioning.md](docs/competitive-positioning.md) — what Renzu does and does not compete on
- [SECURITY.md](SECURITY.md) — security reporting channel and fault API threat model
- [CONTRIBUTING.md](CONTRIBUTING.md) — contributor workflow and architectural decision process
- [docs/THIRD-PARTY-LICENSES.md](docs/THIRD-PARTY-LICENSES.md) — third-party image licenses
- [docs/cli-report-contract.md](docs/cli-report-contract.md) — report schema, CLI output modes, and exit codes

## What you can do with it

- Start eight pinned containers with one Docker Compose command.
- Exercise a gateway and orders service with request tracing, fault injection,
  and health/readiness endpoints that reflect telemetry export health.
- Query traces in Tempo through Grafana Explore, metrics in Prometheus, and
  logs in Loki.
- Prove log/trace correlation: a traced request produces a Loki log with a
  native `traceid`, and the same ID resolves to a Tempo trace.
- Run a scenario or load test and save a JSON report with trace deep links.
- Prove the local stack end-to-end with `renzu verify`: it checks stack health,
  trace reachability in Tempo, log/trace correlation between Loki and Tempo,
  and metrics/report sanity in Prometheus, printing a versioned JSON envelope
  with `--json`.
- Run a fast confidence check with `renzu smoke`: it checks stack readiness,
  sends one traced request, and probes Prometheus for a request metric,
  printing a versioned JSON envelope with `--json`.

## Requirements

- Linux, Docker Engine with Compose V2 (`docker compose`).
- Rust toolchain pinned in `rust-toolchain.toml` (currently 1.97.0).
- About 3.75 GiB RAM and 3.75 CPU cores for the container limits.
- Loopback ports: `3000`, `3100`, `3200`, `4317`, `4318`, `4319`, `8080`,
  `8081`, `9090`, `9464`, and `13133`. Port `5432` is added only by the local
  opt-in Compose overlay.

## Quickstart

```bash
# 1. Build and test the Rust workspace.
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Check local prerequisites (Docker, ports, config, reports dir).
cargo run -p renzu -- doctor

# 3. Start the local stack. `renzu up` creates a git-ignored `.env` with
#    random local credentials on first run and waits for readiness.
cargo run -p renzu -- up

# 4. Generate traffic.
curl -fsS http://127.0.0.1:8080/health
curl -fsS http://127.0.0.1:8080/order/demo-1

# 5. Inspect telemetry in Grafana at http://127.0.0.1:3000.
#    Login credentials are in the local `.env` created by `renzu up`.
#    Explore -> Tempo for traces, Loki for logs, Prometheus for metrics.

# 6. Tear down. Add `-v` manually with docker compose to remove named volumes.
cargo run -p renzu -- down
```

`renzu up` uses `compose.yaml` plus `compose.local.yaml` when the local overlay
is present. It creates `.env` only when missing (mode 0600, random local-only
credentials) and never overwrites an existing file. The base `compose.yaml`
publishes no PostgreSQL host port and requires Grafana credentials from the
environment; `.env.example` is the reference template. `.env` is ignored by Git.

Manual fallback (same stack, explicit Compose files):

```bash
cp .env.example .env
docker compose -f compose.yaml -f compose.local.yaml up -d
# ... use the stack ...
docker compose -f compose.yaml -f compose.local.yaml down
```

If host port `5432` is already in use, create an untracked Compose override that
maps a different host port (for example `15432:5432`) and pass it after the
local overlay to both `up` and `down`:
`docker compose -f compose.yaml -f compose.local.yaml -f <override-file> up -d`.
You can pass the same override to the CLI with `renzu up --compose-file <file>`
or `renzu down --compose-file <file>`. The proof scripts accept the same extra
file via `RENZU_COMPOSE_OVERRIDE=<override-file> ./scripts/ci-local.sh`.
Inter-service DNS is unaffected.

### Run the proof scripts

With the stack running:

```bash
./scripts/verify-infrastructure.sh        # health, startup/shutdown behavior
./scripts/e2e-trace-visualization.sh      # synthetic trace is queryable in Tempo
./scripts/e2e-log-trace-correlation.sh    # real request: Loki log -> Tempo trace
./scripts/e2e-metrics-report.sh           # Prometheus counter + saved JSON report
./scripts/e2e-incident-journey.sh         # baseline vs db-latency, compare, Tempo
./scripts/demo.sh                         # baseline -> fault -> compare -> diagnose -> report demo
```

The correlation script sends `GET /order/<unique-id>` to the gateway, finds the
matching application log in Loki, reads its `traceid`, and asserts that Tempo
returns the same trace with a span for that order. The metrics script generates
gateway traffic, asserts that `renzu_http_requests_total` is queryable in
Prometheus, runs a short baseline load test, and checks the saved report. The
incident-journey script reproduces the full latency investigation below using
an isolated reports directory. All scripts leave Compose running.

CI runs a fast E2E lane on pushes and pull requests: infrastructure verification,
trace visualization, log/trace correlation, and metrics/report. The slower
incident-journey E2E is reserved for the nightly full suite at 03:00 UTC on
`main` and for manual `workflow_dispatch` runs. `scripts/ci-local.sh` is the
single local command that mirrors CI: it runs `cargo fmt`, `cargo clippy`,
`cargo test`, OTel Collector config validation against the pinned image, and all
E2E scripts (including incident journey).

### Investigate a latency incident

For a copy-pasteable walkthrough with expected markers, telemetry checks, and
cleanup guidance, see
[docs/runbooks/investigate-incident.md](docs/runbooks/investigate-incident.md).

Run the baseline and faulted workloads against `/ready`, the endpoint where the
database-latency fault is injected. The default load-test target (`/health`)
does not inject latency, so the `--url` flag is required:

```bash
cargo run -p renzu -- load-test --scenario baseline \
  --url http://127.0.0.1:8080/ready --duration 10 --rate 20
# -> run id: baseline-<timestamp>

cargo run -p renzu -- load-test --scenario db-latency \
  --url http://127.0.0.1:8080/ready --duration 10 --rate 20
# -> run id: db-latency-<timestamp>

cargo run -p renzu -- compare <baseline-run-id> <db-latency-run-id>
cargo run -p renzu -- diagnose <db-latency-run-id>
```

The fault adds 200 ms to each `/ready` request and is cleaned up automatically
when the load test ends. Compare prints a compatibility warning because the
scenario names differ; the p95 delta still shows the injected latency. Reports
include best-effort Tempo API links for the slowest requests; the E2E script
verifies traces independently through Tempo's search API because those links
use client-generated IDs that are not guaranteed to resolve.

### Readiness and telemetry export failures

Both application services expose `/ready` for orchestration and troubleshooting.
It reports `not ready` when the database is unreachable or when any span or log
export has failed. The response also includes cumulative exporter failure
counts:

```json
{
  "status": "ready",
  "service": "gateway",
  "span_export_failures": 0,
  "log_export_failures": 0
}
```

The counters never reset while the process runs; a restart is required to clear
them after a transient export outage.

## CLI workflow

```bash
cargo run -p renzu -- doctor
cargo run -p renzu -- status
cargo run -p renzu -- status --output json
cargo run -p renzu -- --help
cargo run -p renzu -- scenario list
cargo run -p renzu -- load-test --scenario baseline --duration 10 --rate 20
cargo run -p renzu -- report <run-id>
cargo run -p renzu -- report list
cargo run -p renzu -- report list --json
cargo run -p renzu -- report prune --scenario baseline --force
cargo run -p renzu -- compare <baseline-run-id> <comparison-run-id>
cargo run -p renzu -- diagnose <run-id>
cargo run -p renzu -- verify
cargo run -p renzu -- verify --json
cargo run -p renzu -- smoke
cargo run -p renzu -- smoke --json
cargo run -p renzu -- completions bash
cargo run -p renzu -- completions zsh
cargo run -p renzu -- completions fish
cargo run -p renzu -- init
```

`renzu doctor` checks the resolved config, Docker CLI, Compose V2, Docker daemon,
the loopback ports published by `compose.yaml`, and the resolved `reports_dir`.
Every failed check names the problem and a concrete fix; it exits 0 when all
checks pass, 1 when a prerequisite fails, and 2 for a config or usage error.
Port checks are advisory: another process can bind a port after doctor runs.
See [the troubleshooting runbook](docs/runbooks/troubleshooting.md) for fixes.

A load test writes `./reports/<run-id>.json`, or the `reports_dir` resolved by
`Config` (`RENZU_REPORTS_DIR` > config file > default). Reports include Tempo
API and Grafana Explore links for error and slowest requests. The links use
client-generated `traceparent` IDs; the services extract and inject W3C Trace
Context, so gateway and orders spans share that trace ID. Links remain
best-effort because they depend on export timing. Set `RENZU_TEMPO_URL` and
`RENZU_GRAFANA_URL`, or the matching config fields, if those services are not
on their default loopback ports.

### Output modes and exit codes

`report show`, `report list`, `report prune`, `compare`, `diagnose`, `status`,
`version`, `doctor`, `verify`, and `smoke` print deterministic human-readable
text by default and emit stable JSON with `--json`. The global `--output
json|text` flag (A-19) is authoritative over any per-command `--json` flag:
`--output json` forces JSON, `--output text` forces text, and when absent
`--json` applies. `status` gained JSON output via `--output json`.
On-disk reports use schema version 1, carried in `schema_version`; `compare --json`,
`diagnose --json`, and `version --json` use a separately versioned CLI output
envelope, also at version 1. `doctor --json` has its own v1 schema envelope, and
`verify --json` uses its own v1 envelope with `schema_version`, `target`, `ok`,
and `checks`. `status --output json` uses the CLI output schema v1 envelope with
`schema_version`, `target`, `ok`, and `services`. `smoke --json` uses its own v1
envelope with `schema_version`, `target`, `ok`, and `checks`. `report list --json`
uses the CLI output schema v1 envelope with `schema_version`, `target`, and
`reports`. Command results go to stdout; command errors and structured warnings
go to stderr. Exit codes are stable: `0` success, `2` usage or config parse
error, and `1` command failure (unknown run ID, unreadable or unsupported report,
doctor prerequisite failure, or internal error).
See [the CLI/report contract](docs/cli-report-contract.md) for field and
compatibility rules.

### Version information

`renzu --version` (or `-V`) prints the package version. `renzu version` prints
the package version plus the supported report, CLI output, and config schema
versions; `renzu version --json` emits a versioned JSON envelope. Version
output does not load configuration, so it works with a missing or invalid
config. The package version stays `0.0.0` until a maintainer approves a
release. Optional build metadata appears only when `RENZU_BUILD_METADATA` is
set at compile time.

### Shell completions

`renzu completions <shell>` prints a completion script for `bash`, `zsh`, or
`fish` to stdout. Install it for your shell:

```bash
# bash
renzu completions bash > ~/.bash_completion.d/renzu
# zsh
renzu completions zsh > ~/.zsh/completions/_renzu
# fish
renzu completions fish > ~/.config/fish/completions/renzu.fish
```

Restart your shell or source the completion file for tab completion to take
effect.

`up`, `status`, and `down` use `compose.yaml` with the `compose.local.yaml`
overlay from the current directory unless `compose_file` is resolved from
config or `--compose-file` is set. An explicit compose file is used alone,
without the local overlay.

## Configuration

`Config` is the single source of truth for CLI-owned settings. Run
`renzu config validate` to see the resolved, secret-redacted values and the
config schema version. `renzu --config <path>` overrides `RENZU_CONFIG_FILE`;
the default file is `renzu.json` in the working directory. A missing default
file is allowed, but a missing explicitly named file is an error. A
`renzu.<target>.json` overlay in the same directory is applied after the base
file. Precedence is command flag (where supported) > `RENZU_*` environment
variable > config file > default. For `up`, `status`, and `down`, `--target`
overrides `RENZU_TARGET` before the target-specific overlay is loaded. Invalid
values fail before any command handler runs with exit code 2.

Telemetry starts before CLI parsing, so `RENZU_ENVIRONMENT` and
`RENZU_LOG_LEVEL` are read directly during subscriber setup. All CLI features
after startup use `Config`. To change CLI behavior that is not telemetry
startup, use the config file, a `RENZU_*` variable, or the documented command
flag.

| Variable | Used by | Default | Purpose |
|---|---|---|---|
| `RENZU_OTLP_ENDPOINT` | gateway, orders | `http://127.0.0.1:4318/v1/traces` | Collector OTLP/HTTP base; `/v1/logs` is derived from it |
| `RENZU_OTLP_METRICS_ENDPOINT` | gateway | `http://127.0.0.1:4318/v1/metrics` | Collector OTLP/HTTP metrics receiver |
| `RENZU_CONFIG_FILE` | `renzu` | `renzu.json` in CWD | Config file path; `--config` overrides it |
| `RENZU_LOG_LEVEL` | gateway, orders, CLI telemetry startup | `info` | `tracing` filter |
| `RENZU_ENVIRONMENT` | gateway, orders, CLI telemetry startup | `local` | Resource attribute |
| `RENZU_FAULT_API_TOKEN` | gateway, `renzu`, E2E scripts | unset (gateway) / `local-fault-token` (Compose) | Enables `/faults/*` and is required as a bearer token |
| `RENZU_FAULT_TTL_SECONDS` | `renzu` | unset (derived: `300`s scenarios, duration + `60`s load tests) | Overrides CLI fault expiry, bounded to 1–3600 seconds |
| `GF_SECURITY_ADMIN_USER` | Grafana | required | Set from `.env`; the example uses local-only `admin` |
| `GF_SECURITY_ADMIN_PASSWORD` | Grafana | required | Set from `.env`; the example uses local-only `admin` |
| `RENZU_DB_USER` / `RENZU_DB_PASSWORD` / `RENZU_DB_NAME` | Postgres | `renzu` / `renzu` / `renzu` | Local-only defaults |
| `RENZU_TEMPO_URL` | `renzu` | `http://127.0.0.1:3200` | Report trace links |
| `RENZU_GRAFANA_URL` | `renzu` | `http://127.0.0.1:3000` | Report Explore links |
| `RENZU_REPORTS_DIR` | `renzu` | `./reports` | Report output directory |

Port `4317` is the Collector's gRPC receiver. The applications use OTLP/HTTP
exporters and must target `4318`.

## Known limitations

- Local lab only: loopback ports, opt-in local credentials, and no production
  storage or access control. The fault endpoints on the gateway are disabled
  unless `RENZU_FAULT_API_TOKEN` is set, and enabled endpoints require that token
  as a bearer credential. Faults expire automatically after a bounded TTL, and
  enable, disable, and expiry events are emitted as structured audit logs. TTL
  state is in-memory, so a gateway restart also clears active faults.
- Loki labels application OTLP log streams `service_name=unknown_service`;
  `traceid` and `spanid` are in the log line, not indexed labels. Grafana has a
  log-to-trace derived field, but trace-to-log UI linking is not configured.
- Requests that arrive without a valid `traceparent` start a new root trace in
  the gateway; only requests carrying trace context are joined across services.
- Workspace tests assume no application is already bound to the gateway and
  orders loopback ports. Stop `gateway` and `orders` before running
  `cargo test --workspace` against a live Compose stack.
- No profiler or autonomous remediation. P1/P2 backlog items are not part of
  this MVP.

## Documentation

- `docs/PRD.md` — product requirements.
- `docs/FEATURES.md` — feature backlog, status, and verification notes.
- `docs/ARCHITECTURE.md` and `docs/decisions/` — architecture and ADRs.
- `docs/LIMITATIONS.md` — what Renzu does not do.
- `docs/runbooks/local-infrastructure.md` — ports, health checks, and smoke tests.
- `docs/runbooks/troubleshooting.md` — `renzu doctor` checks and concrete fixes.
- `docs/experiments/connection-pool-exhaustion.md` — published incident walkthrough.
- `TODO.md` — maintainer-owned next actions (local file, not committed).
