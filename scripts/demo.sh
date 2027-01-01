#!/usr/bin/env bash
set -euo pipefail

# Known-good demo: baseline -> fault -> compare -> diagnose -> report.
#
# Runs the full latency-incident demonstration against a local Compose stack,
# with stable output markers at every step. Brings the stack up and tears it
# down itself, so it can be run from a clean checkout without reading source.
#
# Usage:
#   ./scripts/demo.sh
#
# Prerequisites: Docker Engine with Compose V2, the pinned Rust toolchain, and
# free loopback ports (see docs/runbooks/quickstart.md).
#
# Exits 0 on success, non-zero on any assertion failure.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GATEWAY_URL="${RENZU_GATEWAY_URL:-http://127.0.0.1:8080}"
TEMPO_URL="${RENZU_TEMPO_URL:-http://127.0.0.1:3200}"
RENZU_FAULT_API_TOKEN="${RENZU_FAULT_API_TOKEN:-local-fault-token}"
REPORTS_DIR="$(mktemp -d)"
DURATION=5
RATE=10

cleanup() {
    rm -rf "$REPORTS_DIR"
}
trap cleanup EXIT

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

run_id_from_output() {
    printf '%s\n' "$1" | sed -n 's/^run id: //p' | tail -1
}

wait_for_http() {
    local url="$1" label="$2" timeout="$3"
    local deadline=$(( $(date +%s) + timeout ))
    while [[ $(date +%s) -lt $deadline ]]; do
        if curl -sf --max-time 3 "$url" >/dev/null 2>&1; then
            echo "==> ${label} reachable"
            return 0
        fi
        sleep 1
    done
    fail "${label} did not become reachable within ${timeout}s: ${url}"
}

measure_ready_ms() {
    curl -sS --max-time 10 -o /dev/null -w '%{time_total}' \
        "${GATEWAY_URL}/ready" | python3 -c \
        'import sys; print(float(sys.stdin.read().strip()) * 1000.0)'
}

echo "==> demo: checking prerequisites"
export RENZU_FAULT_API_TOKEN
export RENZU_REPORTS_DIR="$REPORTS_DIR"
cd "$REPO_ROOT"
doctor_output=$(cargo run -q -p renzu -- doctor 2>&1) || {
    printf '%s\n' "$doctor_output" >&2
    fail "renzu doctor failed"
}

echo "==> demo: starting stack"
up_output=$(cargo run -q -p renzu -- up 2>&1) || {
    printf '%s\n' "$up_output" >&2
    fail "renzu up failed"
}

echo "==> demo: verifying stack readiness"
wait_for_http "${GATEWAY_URL}/health" "Gateway" 30
wait_for_http "${TEMPO_URL}/ready" "Tempo" 30

echo "==> demo: baseline latency before fault injection"
baseline_pre_ms=$(measure_ready_ms)
python3 - "$baseline_pre_ms" <<'PY'
import sys
ms = float(sys.argv[1])
if ms >= 150:
    print(f"FAIL: /ready already slow before fault ({ms:.1f} ms)", file=sys.stderr)
    raise SystemExit(1)
print(f"PASS: pre-fault /ready latency {ms:.1f} ms")
PY

echo "==> demo: running baseline load test"
baseline_output=$(cargo run -q -p renzu -- load-test \
    --scenario baseline \
    --url "${GATEWAY_URL}/ready" \
    --duration "$DURATION" --rate "$RATE" 2>&1) || {
    printf '%s\n' "$baseline_output" >&2
    fail "baseline load test failed"
}
baseline_id=$(run_id_from_output "$baseline_output")
[[ -n "$baseline_id" ]] || fail "baseline load test did not print a run id"

echo "==> demo: running faulted load test"
faulted_output=$(cargo run -q -p renzu -- load-test \
    --scenario db-latency \
    --url "${GATEWAY_URL}/ready" \
    --duration "$DURATION" --rate "$RATE" 2>&1) || {
    printf '%s\n' "$faulted_output" >&2
    fail "faulted load test failed"
}
faulted_id=$(run_id_from_output "$faulted_output")
[[ -n "$faulted_id" ]] || fail "faulted load test did not print a run id"

echo "==> demo: asserting reports and latency delta"
python3 - "$REPORTS_DIR" "$baseline_id" "$faulted_id" <<'PY'
import json
import sys

reports_dir, baseline_id, faulted_id = sys.argv[1:4]

def load(run_id, expected_scenario):
    path = f"{reports_dir}/{run_id}.json"
    try:
        with open(path, encoding="utf-8") as handle:
            report = json.load(handle)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"FAIL: cannot read report {path}: {exc}", file=sys.stderr)
        raise SystemExit(1)
    if report.get("run_id") != run_id:
        print(f"FAIL: report run_id mismatch in {path}", file=sys.stderr)
        raise SystemExit(1)
    if report.get("schema_version") != 1:
        print(f"FAIL: report schema_version != 1 in {path}", file=sys.stderr)
        raise SystemExit(1)
    if report.get("scenario") != expected_scenario:
        print(
            f"FAIL: scenario {report.get('scenario')!r} != {expected_scenario!r}",
            file=sys.stderr,
        )
        raise SystemExit(1)
    if report.get("completion_status") != "complete":
        print(
            f"FAIL: report completion_status={report.get('completion_status')!r} "
            f"!= 'complete' in {path}",
            file=sys.stderr,
        )
        raise SystemExit(1)
    return report

baseline = load(baseline_id, "baseline")
faulted = load(faulted_id, "db-latency")

base_p95 = baseline["latency"]["p95_ms"]
fault_p95 = faulted["latency"]["p95_ms"]
delta = fault_p95 - base_p95
print(f"baseline p95: {base_p95:.1f} ms")
print(f"faulted p95:  {fault_p95:.1f} ms")
print(f"p95 delta:    {delta:.1f} ms")
if delta < 150:
    print(
        f"FAIL: expected >=150 ms p95 increase from the 200 ms fault, got {delta:.1f} ms",
        file=sys.stderr,
    )
    raise SystemExit(1)
    print("PASS: injected latency is visible in the faulted report")
PY

echo "==> demo: comparing baseline vs faulted"
compare_output=$(cargo run -q -p renzu -- compare "$baseline_id" "$faulted_id" 2>&1) || {
    printf '%s\n' "$compare_output" >&2
    fail "renzu compare failed"
}
python3 - "$compare_output" <<'PY'
import sys
text = sys.argv[1]
lines = [line for line in text.splitlines() if line.strip().startswith("Latency p95 (ms)")]
if len(lines) != 1:
    print("FAIL: compare output does not contain exactly one p95 row", file=sys.stderr)
    raise SystemExit(1)
columns = lines[0].split()
if len(columns) < 6:
    print(f"FAIL: malformed p95 row: {lines[0]!r}", file=sys.stderr)
    raise SystemExit(1)
try:
    absolute = float(columns[5])
except ValueError:
    print(f"FAIL: p95 absolute delta is not numeric: {columns[5]!r}", file=sys.stderr)
    raise SystemExit(1)
if absolute <= 0:
    print(f"FAIL: p95 absolute delta not positive: {absolute}", file=sys.stderr)
    raise SystemExit(1)
print(f"PASS: compare reports a positive p95 delta ({absolute:.1f} ms)")
PY

echo "==> demo: diagnosing faulted run"
diagnose_output=$(cargo run -q -p renzu -- diagnose "$faulted_id" 2>&1) || {
    printf '%s\n' "$diagnose_output" >&2
    fail "renzu diagnose failed"
}
if ! printf '%s\n' "$diagnose_output" | grep -q 'hypotheses:'; then
    fail "diagnose output missing hypotheses section"
fi
echo "PASS: diagnose produced hypotheses"

echo "==> demo: reporting both runs"
for run_id in "$baseline_id" "$faulted_id"; do
    report_output=$(cargo run -q -p renzu -- report show "$run_id" 2>&1) || {
        printf '%s\n' "$report_output" >&2
        fail "renzu report show $run_id failed"
    }
    if ! printf '%s\n' "$report_output" | grep -qE '^[[:space:]]*completion:[[:space:]]+Complete$'; then
        fail "report for $run_id is not marked Complete"
    fi
done
echo "PASS: both reports are complete"

echo "==> demo: verifying fault cleanup"
post_ms=$(measure_ready_ms)
python3 - "$post_ms" <<'PY'
import sys
ms = float(sys.argv[1])
if ms >= 150:
    print(f"FAIL: /ready still slow after fault cleanup ({ms:.1f} ms)", file=sys.stderr)
    raise SystemExit(1)
print(f"PASS: /ready latency restored after cleanup ({ms:.1f} ms)")
PY

echo "==> demo: tearing down stack"
down_output=$(cargo run -q -p renzu -- down 2>&1) || {
    printf '%s\n' "$down_output" >&2
    fail "renzu down failed"
}

echo "PASS: demo complete"
echo "   baseline run: $baseline_id"
echo "   faulted run:  $faulted_id"
echo "   reports:      $REPORTS_DIR (cleaned up on exit)"
