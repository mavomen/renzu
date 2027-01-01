# CLI and report contract (v1)

**Status:** Implemented for A-04 and A-14; configuration contract added by A-07;
`doctor` output added by A-08.
**Applies to:** `renzu report`, `renzu compare`, `renzu diagnose`,
`renzu version`, `renzu config validate`, `renzu doctor`, `renzu verify`, and
the report files they read. Global `--output json|text` remains out of scope
and belongs to A-19. `verify` owns its own per-command `--json` v1 envelope.

## Versioned artifacts

| Artifact | Version field | Current value | Source of truth |
|---|---|---:|---|
| `./reports/<run-id>.json` | `schema_version` | 1 | `report::REPORT_SCHEMA_VERSION` |
| `compare --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `diagnose --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `version --json` envelope | `schema_version` | 1 | `renzu::CLI_OUTPUT_SCHEMA_VERSION` |
| `report --json` output | `schema_version` | 1 | the report file itself |
| Resolved `Config` | `config_schema_version` | 1 | `config::CONFIG_SCHEMA_VERSION` |
| `doctor --json` envelope | `schema_version` | 1 | `doctor::DOCTOR_OUTPUT_SCHEMA_VERSION` |
| `verify --json` envelope | `schema_version` | 1 | `renzu::VERIFY_OUTPUT_SCHEMA_VERSION` |

The on-disk report schema, the CLI output envelope, the configuration contract,
and doctor output are versioned **independently**: a report file may gain fields
without changing `compare --json`, and the config contract may change without
bumping either output schema. All four start at version 1.

## Report file schema v1

A load test writes `<reports_dir>/<run-id>.json`, where `reports_dir` comes
from the resolved `Config` (`RENZU_REPORTS_DIR` > config file > `./reports`).
Run IDs are `<scenario>-<epoch-ms>`.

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

| Command | Default (no flag) | With `--json` or `--output json` |
|---|---|---|
| `report show <id>` | deterministic text report | pretty-printed `RunReport`, including `schema_version` |
| `report list` | deterministic report table | versioned report list JSON envelope |
| `report prune` | dry-run listing (no deletion) | deletion summary |
| `compare <left> <right>` | deterministic side-by-side table | versioned JSON envelope |
| `diagnose <id>` | deterministic hypothesis list | versioned JSON envelope |
| `status` | deterministic service list | versioned status JSON envelope |
| `version` | package and schema version text | versioned JSON envelope |
| `doctor` | deterministic check list with fixes | doctor-schema JSON envelope |
| `verify` | deterministic check list with fixes | versioned verify JSON envelope |
| `smoke` | deterministic check list with fixes | versioned smoke JSON envelope |

The global `--output json|text` flag (A-19) is authoritative over any per-command
`--json` flag: `--output json` forces JSON, `--output text` forces text, and when
absent the per-command `--json` flag applies. `--output` is accepted by every
subcommand but only changes rendering for `status`, `report show`, `report list`,
`report prune`, `compare`, `diagnose`, `verify`, and `doctor`. `version` is out
of scope for A-19 and keeps its own `--json` flag.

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
`config_schema_version`, `cli_output_schema_version`, and `build_metadata`
(`null` when no compile-time metadata was supplied). `renzu --version` and
`renzu -V` print the package version only. Version output does not load
configuration, so it succeeds with a missing or invalid config.

`doctor --json` fields: `schema_version`, `target`, `ok`, and `checks`. Each
check has `name`, `status` (`ok`, `fail`, or `skip`), `detail`, and `fix`
(`null` unless the check failed). Check order is stable: `config`, then
Docker CLI, Compose V2, daemon, and required ports for the `local` target (one
`local prerequisites` `skip` check for other targets), then `reports_dir`.
Failed checks are results: the envelope is printed to stdout and the command
exits 1. Doctor checks are advisory: a free port can be taken before `renzu up`.
The doctor schema is intentionally not added to `version --json`; it is reported
by the doctor envelope itself.

## Examples

Checked-in synthetic schema-v1 report fixtures live under
[`docs/examples/reports/`](../docs/examples/reports/) (see
[`docs/examples/README.md`](../docs/examples/README.md)). They cover a completed
baseline run, a completed faulted run with telemetry/SLO fields, and an
interrupted incomplete run with warnings. They are anonymized (no secrets,
credentials, real hostnames, or host-specific paths) and are asserted by tests
to stay in sync with `REPORT_SCHEMA_VERSION` and `read_report`.

`verify --json` fields: `schema_version`, `target`, `ok`, and `checks`. Each
check has `name`, `status` (`ok` or `fail`), `detail`, and `fix` (`null` unless
the check failed). Check order is stable: `stack_health`, `trace_reachability`,
`log_trace_correlation`, then `metrics_report_sanity`. A failed check still
produces a result envelope printed to stdout with exit code 1; it is not an
error path and writes nothing to stderr.

`status --json` fields: `schema_version`, `target`, `ok`, and `services`. Each
service has `service` and `health` (`healthy`, `running`, `unhealthy`, `stopped`,
or `unknown`). `ok` is `true` only when every observed service is ready
(`healthy` or `running`). Exit code 0 when all services are ready, 1 otherwise.

`smoke --json` fields: `schema_version`, `target`, `ok`, and `checks`. Each check
has `name`, `status` (`ok` or `fail`), `detail`, and `fix` (`null` unless the
check failed). Check order is stable: `stack_readiness`, `traced_request`, then
`metric_proof`. A failed check still produces a result envelope printed to stdout
with exit code 1; it is not an error path and writes nothing to stderr.

`report list --json` fields: `schema_version`, `target`, and `reports`. Each
report entry has `run_id`, `scenario`, `completion_status`, `duration_secs`,
`counts_total`, `counts_successful`, `counts_failed`, `latency_p95_ms`,
`throughput_rps`, `start_time`, and `file`. Entries are sorted by run ID.
When no reports exist, `reports` is an empty array.

`report prune` prints a deletion summary to stdout (e.g. `deleted N report(s)`
or `would delete N report(s) (use --force to delete)`). Without `--force` no
files are removed. Requires at least one of `--scenario`, `--older-than`, or
`--all`.

### Configuration contract v1

`renzu config validate` prints `config schema version: 1` followed by a
secret-redacted view of the resolved settings. The config file path is
`--config <path>` > `RENZU_CONFIG_FILE` > `renzu.json` in the working directory.
A missing default file is allowed; a missing explicitly named file is an error.
Where a command flag exists for a setting, it wins; otherwise precedence is
`RENZU_*` environment variables > config file > defaults. Lifecycle `--target`
overrides `RENZU_TARGET` before the config file is resolved. A
`renzu.<target>.json` overlay in the same directory is applied after the base
config file.

`fault_ttl_seconds` is optional. When unset, the runner uses 300 seconds for a
standalone scenario or workload duration plus 60 seconds (capped at 3600) for a
load test. `config validate` shows `300 (derived)` for an unset value; it never
presents a derived value as explicitly configured.

Every command except `version` loads and validates configuration before its
handler runs. Invalid configuration exits 2 and writes no result to stdout. All
commands print `fix: <remediation>` with the error, using
`ConfigError::fix_hint()`. `doctor` is the one exception that renders a config
error itself: it writes `[fail] config: <error>` and `fix: <remediation>` to
stderr and still exits 2 with no stdout result. `fault_api_token` and
`grafana_password` are always redacted. Telemetry initialization is the
documented exception: it reads `RENZU_ENVIRONMENT` and `RENZU_LOG_LEVEL`
directly before CLI parsing because the tracing subscriber is installed first.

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
| 0 | Success | Report printed; incompatible/insufficient-data result reported; all doctor checks passed; all verify checks passed. |
| 2 | Usage or config parse error | Unknown flag, missing argument, invalid `renzu.json`, invalid value, `verify` with a non-local target. |
| 1 | Command failure | Unknown run ID, unreadable/corrupt/unsupported report, doctor prerequisite failure, any verify check failing, internal error. |

`--help` exits 0. Clap usage errors use clap's exit code (2). Command errors are
mapped centrally through `CliError::exit_code()` and rendered through
`CliError::render()`; per-command handlers return a `CliError` rather than
choosing their own failure code.

`CliError::render()` prefixes failures with a stable category (`usage error`,
`orchestration error`, `internal error`, or `not implemented`). Except where a
handler already supplied a `fix:` line, it appends one actionable line. Docker
daemon/permission failures, port conflicts, unreachable local health/fault
endpoints, and invalid configuration each map to a distinct hint. This does not
change the exit-code table or the doctor-specific config rendering path above.

## Versioning policy

- All six schema versions start at 1 and change only by maintainer decision.
- Backward-compatible additions keep the same version. Readers ignore unknown
  fields; new fields need serde defaults when read from older files. The config
  file rejects unknown fields, so a new config key is additive only when the
  reader is updated in the same change.
- Breaking changes bump the version, require a written migration in this note,
  and keep the previous reader supported until explicitly deprecated.
- Any change to these contracts updates this note, `README.md`, the relevant
  ADR, and the CLI tests in the same change.
- `--json` is a per-command flag; the global `--output json|text` flag (A-19)
  is authoritative over `--json` and does not change the envelopes defined above.
- Verbatim UX snapshots live in `apps/renzu/tests/golden/` and are checked by
  `apps/renzu/tests/golden.rs` (`cargo test -p renzu --test golden`). They assert
  help text, key errors, and report/list/compare/diagnose output, including exit
  codes and stdout/stderr separation. Fixtures use fixed run IDs and timestamps;
  only the per-test temp directory is normalized to `<DIR>`. Intended output
  changes require updating the matching snapshot in the same change.

## Related

- ADR-0011: CLI and report contract versioning.
- ADR-0012: CLI configuration contract.
- `README.md` — CLI workflow and output modes.
- `docs/PRD.md` — FR-07 diagnostic reports and CLI requirements.
