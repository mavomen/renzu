# Known-good incident path: baseline, fault, evidence

This is the supported manual walkthrough for the latency-incident journey. It
uses the existing CLI only; there is no new `verify` or demo command here. Run
it from the repository root on a local-first checkout.

The flow produces two schema-v1 reports, a positive latency comparison, a
rule-based diagnosis, and telemetry references that can be checked in Grafana.
It complements [`scripts/e2e-incident-journey.sh`](../../scripts/e2e-incident-journey.sh),
which automates the same proof with an isolated reports directory.

Renzu is a development lab, not a production monitoring platform.

## Prerequisites

- Docker Engine with Compose V2 and the Rust toolchain pinned by
  `rust-toolchain.toml`.
- Free loopback ports listed in [quickstart.md](quickstart.md).
- A shell kept open for the whole walkthrough.
- A local-only fault token that both Compose and the host CLI use. The CLI does
  not read `.env` directly, so export it before `renzu up`; shell environment
  values take precedence over `.env` during Compose interpolation.

```bash
export RENZU_FAULT_API_TOKEN='replace-with-a-local-only-value'
```

Do not print this value, paste it into issues, or commit `.env`. If the stack
was already started from an existing `.env`, use that value instead without
printing it:

```bash
export RENZU_FAULT_API_TOKEN="$(sed -n 's/^RENZU_FAULT_API_TOKEN=//p' .env | tail -n 1)"
```

The snippets below assume `set -euo pipefail` so a failed step stops the
walkthrough. Stop manually if you run them without it.

## 1. Check and start the stack

```bash
set -euo pipefail

cargo run -p renzu -- doctor
cargo run -p renzu -- up
cargo run -p renzu -- status
cargo run -p renzu -- status --output json
```

Expected markers:

- `doctor` prints `[ok]` lines and exits 0. A failure prints a `fix:` line and
  exits 1; invalid config or usage exits 2.
- `up` prints `environment ready (target: local)` followed by the Grafana and
  gateway URLs and a `Troubleshooting: renzu doctor` pointer.
- `status` reports the running local environment.

If any step fails, follow the `fix:` line and see
[troubleshooting.md](troubleshooting.md) before continuing.

For a fast confidence check before running load tests, use `renzu smoke`:

```bash
cargo run -p renzu -- smoke
```

It checks stack readiness, sends one traced request, and probes Prometheus for
a request metric — a bounded subset of `renzu verify`. Print JSON with
`--json`. If smoke fails, fix the reported issue before running load tests.

The same baseline → fault → compare → diagnose → report flow is available as
one scripted command:

```bash
./scripts/demo.sh
```

See `scripts/demo.sh` for the full flow and expected markers, and
[`scripts/e2e-incident-journey.sh`](../../scripts/e2e-incident-journey.sh) for
the automated CI proof.

## 2. Run the baseline workload

Target `/ready`, not `/health`: the database-latency fault is injected on
`/ready`. Capture stdout while still displaying it so the run ID can be reused.

```bash
baseline_output=$(cargo run -q -p renzu -- load-test \
  --scenario baseline \
  --url http://127.0.0.1:8080/ready \
  --duration 5 --rate 10 2>&1 | tee /dev/stderr)
baseline_id=$(printf '%s\n' "$baseline_output" | sed -n 's/^run id: //p' | tail -1)
[[ -n "$baseline_id" ]]
```

Expected markers:

- `run id: baseline-<epoch-ms>`
- `Load test results`, `Scenario: baseline`, `URL: http://127.0.0.1:8080/ready`
- a `p95:` value under `Latency (ms):`
- a saved report at `./reports/<baseline-id>.json` (or the resolved
  `RENZU_REPORTS_DIR`)

## 3. Run the faulted workload

```bash
faulted_output=$(cargo run -q -p renzu -- load-test \
  --scenario db-latency \
  --url http://127.0.0.1:8080/ready \
  --duration 5 --rate 10 2>&1 | tee /dev/stderr)
faulted_id=$(printf '%s\n' "$faulted_output" | sed -n 's/^run id: //p' | tail -1)
[[ -n "$faulted_id" ]]
```

Expected markers:

- `run id: db-latency-<epoch-ms>`
- `Scenario: db-latency` and the same `/ready` URL
- a `p95:` value about 200 ms above the baseline
- a saved report at `./reports/<faulted-id>.json`

The fault is disabled automatically when the load test exits, and cleanup is
verified before the report is written. A report with `completion: Incomplete`
means cleanup or the run itself did not finish; treat it as failed evidence.

## 4. Collect the evidence

```bash
cargo run -q -p renzu -- report "$baseline_id"
cargo run -q -p renzu -- report "$faulted_id"
cargo run -q -p renzu -- compare "$baseline_id" "$faulted_id"
cargo run -q -p renzu -- diagnose "$faulted_id"
```

Expected markers:

- `report`: `Report for run <id>`, `schema version:    1`, `scenario:`,
  `requests:`, `latency p95:`, `telemetry refs:`, and `completion: Complete`.
- `compare`: `Performance comparison`, both run IDs, a `Latency p95 (ms)` row
  with a positive `Abs delta`, and
  `WARNING: incompatible runs — scenario differs: baseline vs db-latency`.
  That warning is expected for this walkthrough and is not a failure.
- `diagnose`: `Diagnosis for run <id> (scenario: db-latency)` and `hypotheses:`.
  With a clean 200 ms fault the p95 may still be labelled
  `acceptable-latency`, because the heuristic threshold is 500 ms; the injected
  latency is proven by the `compare` delta, not by that label. When trace links
  were collected, a `telemetry-available` hypothesis is included.

Machine-readable equivalents are available: `report --json`, `compare --json`,
and `diagnose --json`. Their version fields are described in the
[CLI and report contract](../cli-report-contract.md).

## 5. Check telemetry in Grafana

Open <http://127.0.0.1:3000> and use the credentials in `.env`. In Explore,
search Tempo around the faulted run window and confirm a trace with both a
`gateway` and an `orders` span, with `orders` parented to `gateway`. Correlate a
matching Loki log by its `traceid`, and confirm the request metric in
Prometheus.

Report telemetry references are best-effort deep links; if a link does not
resolve, use Tempo search with the run's time window. The E2E script asserts the
two-service topology independently.

## 6. Confirm cleanup and tear down

```bash
curl -sS -o /dev/null -w 'ready_ms=%{time_total}\n' http://127.0.0.1:8080/ready
cargo run -p renzu -- down
```

After fault cleanup, `/ready` should return to roughly its pre-fault latency
(the E2E script requires under 150 ms). `renzu down` stops and removes the
containers but keeps named volumes. To remove volumes too, use the manual
Compose fallback:

```bash
docker compose -f compose.yaml -f compose.local.yaml down -v
```

## Automated proof

With Docker and enough disk capacity available, the same journey can be checked
end to end:

```bash
./scripts/e2e-incident-journey.sh
```

It uses a fresh temporary reports directory, asserts schema-v1 reports, requires
a p95 delta of at least 150 ms, checks a positive `compare` delta, verifies
fault cleanup, and finds a faulted-workload trace with gateway and orders spans
in Tempo. It leaves Compose running. `scripts/ci-local.sh` includes this script
along with the other E2E lanes.

For failures at any step, start with `renzu doctor`, then
[troubleshooting.md](troubleshooting.md) and the quickstart's manual Compose
fallback. Command failures include a stable category and a `fix:` line.
