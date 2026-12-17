# CLI and report contract (v1)

**Status:** Implemented for A-04; `renzu version` added by A-14. **Applies to:**
`renzu report`, `renzu compare`, `renzu diagnose`, `renzu version`, and the
report files they read. Other command surfaces (`verify`, `doctor`, global
`--output json|text`) are out of scope and belong to A-02, A-08, and A-19.

## Versioned artifacts

| Artifact | Version field | Current value | Source of truth |
|---|---|---:|---|
| `./reports/<run-id>.json` | `schema_version` | 1 | `report::REPORT_SCHEMA_VERSION` |
| `compare --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `diagnose --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `version --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `report --json` output | `schema_version` | 1 | the report file itself |

The on-disk report schema and the CLI output envelope are versioned
**independently**: a report file may gain fields without changing the shape of
`compare --json`, and vice versa. Both start at version 1.

## Report file schema v1

A load test writes `<reports_dir>/<run-id>.json`, where `reports_dir` is
`RENZU_REPORTS_DIR` or `./reports`. Run IDs are `<scenario>-<epoch-ms>`.

| Field | Type | Required | Notes |
|---|---|---|---|
| `run_id` | string | yes | Matches the file name without `.json`. |
| `scenario` | string | yes | Scenario name. |
| `start_time` | string | yes | RFC 3339 UTC timestamp. |
| `duration_secs` | integer | yes | Configured workload duration. |
| `completion_status` | `"complete"` or `"incomplete"` | yes | Interrupted or failed-cleanup runs are `incomplete` and carry a warning. |
| `workload` | object | yes | `scenario`, `duration_secs`, `kind` (`rate` or `concurrency`), `value`, `url`. |
| `counts` | object | yes | `total`, `successful`, `failed`. |
| `latency` | object | yes | `count`, `min_ms`, `max_ms`, `mean_ms`, `p50_ms`, `p95_ms`, `p99_ms`. |
| `throughput_rps` | number | yes | Observed requests per second. |
| `telemetry_references` | array of string | yes | Best-effort Tempo/Grafana links; empty means missing telemetry, which is also recorded as a warning. |
| `warnings` | array of string | yes | Limitations of the run; never silently dropped. |
| `schema_version` | integer | yes | Must equal 1. There is no implicit default. |
| `slo_availability_met` | boolean | no | Defaults to `false` when absent. |
| `slo_latency_met` | boolean | no | Defaults to `false` when absent. |
| `slo_availability_budget_remaining` | number | no | Defaults to `0.0` when absent. |
| `slo_latency_budget_remaining` | number | no | Defaults to `0.0` when absent. |

### Compatibility rules

1. Readers accept only supported schema versions. An unsupported version fails
   with `unsupported report schema_version N ... supported version is 1`, names
   the file, and exits 1. Missing `schema_version` is invalid JSON for this
   contract.
2. Unknown fields are ignored, so an additive v1 field is backward-compatible.
   New optional fields must have a serde default so older reports stay readable.
3. Removing or renaming a field, narrowing its type, or changing its meaning
   requires a new schema version. v1 readers must remain supported until the
   maintainer declares them deprecated.
4. Existing v1 files are never rewritten to a new version. The E2E scripts
   `scripts/e2e-metrics-report.sh` and `scripts/e2e-incident-journey.sh` assert
   `schema_version == 1`; changing the value requires updating them in the same
   change.
5. Reports contain no secrets or credentials. Missing telemetry and interrupted
   runs are recorded as warnings, never as a healthy result.

## CLI output modes

| Command | Default (no flag) | With `--json` |
|---|---|---|
| `report <id>` | deterministic text report | pretty-printed `RunReport`, including `schema_version` |
| `compare <left> <right>` | deterministic side-by-side table | versioned JSON envelope |
| `diagnose <id>` | deterministic hypothesis list | versioned JSON envelope |
| `version` | package and schema version text | versioned JSON envelope |

Text layout is stable within output schema v1: labels and their order do not
change arbitrarily. JSON is the machine-readable contract; text is for humans
and may gain cosmetic lines only with a documented update to this note.

`compare --json` fields: `schema_version`, `left_run_id`, `right_run_id`,
`compatible`, `incompatibility_reason` (`null` when compatible), and `deltas`.
Each delta has `baseline`, `compared`, `absolute`, and `percent`; `percent` is
`null` when the baseline is zero.

`diagnose --json` fields: `schema_version`, `run_id`, `scenario`,
`insufficient_data`, and `hypotheses`. Each hypothesis has `id`, `text`, `kind`
(`observation` or `inference`), `confidence` (`high` or `medium`), `evidence`,
and `uncertainty` (`null` when none). Hypotheses are sorted by confidence,
then id.

`version --json` fields: `schema_version`, `version`, `report_schema_version`,
`cli_output_schema_version`, and `build_metadata` (`null` when no compile-time
metadata was supplied). `renzu --version` and `renzu -V` print the package
version only. Version output does not load configuration, so it succeeds with a
missing or invalid config. There is no config schema version constant yet; that
belongs to A-07's configuration contract.

Incompatible runs and zero-request runs are **successful** results (exit 0).
They are flagged in the output (`compatible: false` with a reason, or
`insufficient_data: true` with no hypotheses), never reported as a clean
comparison or a healthy diagnosis.

## stdout and stderr

- **stdout:** command results (text or JSON), `--help`, and `--version` only. The
  CLI emits no startup log, so stdout is parseable JSON when `--json` is used.
- **stderr:** usage and config errors, command errors, and structured warnings
  from `tracing` (for example a failed Grafana annotation export).
- On failure, no result is written to stdout.
- This applies to the `renzu` CLI; the gateway and orders services keep their
  documented structured logs on their own stdout.

## Exit codes

| Code | Meaning | Examples |
|---:|---|---|
| 0 | Success | Report printed; incompatible/insufficient-data result reported. |
| 2 | Usage or config parse error | Unknown flag, missing argument, invalid `renzu.json`, invalid value. |
| 1 | Command failure | Unknown run ID, unreadable/corrupt/unsupported report, internal error. |

`--help` exits 0. Clap usage errors use clap's exit code (2). Command errors are
mapped centrally through `CliError::exit_code()`; per-command handlers return a
`CliError` rather than choosing their own failure code.

## Versioning policy

- Both versions start at 1 and change only by maintainer decision.
- Backward-compatible additions keep the same version. Readers ignore unknown
  fields; new fields need serde defaults when read from older files.
- Breaking changes bump the version, require a written migration in this note,
  and keep the previous reader supported until explicitly deprecated.
- Any change to these contracts updates this note, `README.md`, the relevant
  ADR, and the CLI tests in the same change.
- `--json` is a per-command flag here; a future global `--output json|text`
  (A-19) must not silently change the envelopes defined above.

## Related

- ADR-0011: CLI and report contract versioning.
- `README.md` — CLI workflow and output modes.
- `docs/PRD.md` — FR-07 diagnostic reports and CLI requirements.
