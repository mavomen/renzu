# TODO

Maintainer-owned backlog. One task at a time. Do not mark a feature DONE on a passing build alone; record real verification.

## Current reality (2027-01-01)

- P0-01 through P0-09 are complete on `develop` (squashed `553c962`, merge `8e44e2a`); `v0.0.0` tag exists on `origin` (`c8d29d3`). Do not create/publish releases or bump versions without explicit maintainer approval.
- Status reconciliation (2027-01-01, updated 2027-01-02): `feat/cli-ux-golden-tests` was merged into `develop`/`origin/develop` as `659a174`. On branch `fix/demo-report-subcommand`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all pass (319 tests: gateway 23+27, orders 12+3, renzu 166+74+13, e2e 1), and `./scripts/demo.sh` passed end-to-end. A-02, A-06, A-15, A-16, A-18, A-19, A-20, A-21, A-24, and A-28 are implemented, documented, and verified; proposed `DONE` pending maintainer confirmation.
- A-04 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop` as `fbffdf4`.
- A-14 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop` as `dab89d2`.
- A-07 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop`/`origin/develop` as `aa7f462`.
- A-08 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop`/`origin/develop` as `459b013`.
- A-03 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop`/`origin/develop` as `742e558`.
- A-10 is `DONE` (maintainer confirmed 2026-12-18), merged to local `develop`/`origin/develop` as `8c685ac`; full `ci-local` passed after disk cleanup and the E2E trace-search fix.
- A-09 is `DONE` (maintainer confirmed 2026-12-18), squashed into `develop`; full `ci-local` passed after the E2E trace-search fix.
- Phase 1 (A-01..A-29) is proposed. No A-task may start without explicit maintainer approval. Only one task may be `IN_PROGRESS` at a time.
- Status values: `PLANNED`, `IN_PROGRESS`, `BLOCKED`, `DONE`, `DEFERRED`.

## Next action (maintainer approval required)

- No task is currently `IN_PROGRESS` (A-24 and A-29 both passed and are proposed `DONE`). Proposed one-line TODO: maintainer confirms/merges A-24 and A-29, then decides which P0 task to tackle next.

## Maintainer-confirmed DONE

- [x] **A-09: One known-good demo path. [DONE]** — squashed into `develop`; full `ci-local` passed after the E2E trace-search fix.
- [x] **A-10: Failure UX polish. [DONE — merged as `8c685ac`]** — full `ci-local` passed after disk cleanup and the E2E trace-search fix.
- [x] **A-03: One-command quickstart. [DONE — merged as `742e558`]**

## Phase 1: v0.1 portable observability lab kit (proposed)

> All tasks below are `[PROPOSED] [PLANNED]` unless marked otherwise. Select exactly one task to approve and mark `[IN_PROGRESS]` before implementation.

- [x] **A-01: Define v0.1 scope (ADR/PRD delta). [DONE]**
  - Goal: declare the product as a portable local observability lab kit (not a production platform); define supported workflow, supported environment, and explicit non-goals.
  - Files to touch: `docs/PRD.md` (project type clarified), `docs/ARCHITECTURE.md` (scope/non-goals clarified), `docs/decisions/0010-v0-1-scope.md` (new ADR).
  - Dependencies: none (maintainer product decision/approval obtained).
  - Acceptance criteria: ADR records decision, supported workflow/environment, and non-goals; PRD/architecture docs are consistent; no planned behavior described as implemented.
  - Verification evidence: `docs/decisions/0010-v0-1-scope.md` created (ADR format matching 0001-0009); `docs/PRD.md` header project type changed to "Open-source, local-first observability lab kit (not a production platform)"; `docs/ARCHITECTURE.md` Section 1 explicitly states it is not a production monitoring platform and lists no production access control, retention, alert routing, or multi-tenancy. `cargo fmt --all -- --check` passes (no Rust source changes).

- [x] **A-02: Add `renzu verify` proof command. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: one CLI command that runs core proofs (stack health, trace reachability, log/trace correlation, metrics/report sanity) and exits non-zero on failure with actionable diagnostics.
  - Files to touch: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs`), `apps/renzu/src/verify.rs` (new), `apps/renzu/tests/cli.rs`, `README.md`, `docs/runbooks/quickstart.md`, `docs/runbooks/troubleshooting.md`, `docs/cli-report-contract.md`, `docs/FEATURES.md`, `TODO.md`. `main.rs` needs no change.
  - Dependencies: A-04 (exit/output contract) is merged; A-19 (global machine-readable output) remains out of scope because `verify` owns a per-command `--json` v1 envelope.
  - Acceptance criteria: `renzu verify` provides the happy-path proof in one command; covers the four proofs; actionable failure messages; stable exit codes; unit/integration tests for success/failure paths; docs updated. Existing E2E scripts remain the CI proof baseline.
  - Verification evidence (2027-01-01): `apps/renzu/src/verify.rs` implements the four proofs with `VERIFY_OUTPUT_SCHEMA_VERSION` v1 envelope and stable exit codes 0/1/2; CLI tests `output_json_for_verify` and `verify_text_output_checks_fail_when_stack_down` pass; README and `docs/cli-report-contract.md` document the command. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass (306 tests, 0 failed). Full live-stack proof remains with the existing E2E scripts.

- [x] **A-03: One-command quickstart. [APPROVED] [DONE — confirmed 2026-12-18; merged to `develop`/`origin/develop` as `742e558`]**
  - Goal: make `renzu up` (or equivalent documented flow) bring up the stack, wait for readiness, and print next actions/URLs; works with documented dependencies only.
  - Files touched: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs`), `apps/renzu/tests/cli.rs`, `README.md`, `docs/runbooks/quickstart.md` (new), `docs/runbooks/troubleshooting.md`, `docs/FEATURES.md`, `TODO.md`.
  - Dependencies: A-01 (supported-environment wording), A-07 (config contract), A-08 (preflight diagnostics) — all merged.
  - Acceptance criteria: clean-machine quickstart documented and smoke-tested; readiness wait is bounded/actionable; output includes next actions/URLs; no hidden local assumptions.
  - Verification evidence (2026-12-18): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (146 unit tests, 46 CLI integration tests, plus remaining workspace/E2E-crate tests; 0 failed). `./scripts/ci-local.sh` passed end-to-end (`==> all checks passed`), including incident journey. Merged `--no-ff` to `develop` and pushed to `origin/develop` as `742e558`; maintainer confirmed `DONE` 2026-12-18.

- [x] **A-04: Stabilize CLI/report contract. [APPROVED] [DONE — confirmed 2026-12-18; merged to local `develop` as `fbffdf4`]**
  - Goal: versioned report schema, documented exit codes, stable JSON/text output for `report`/`compare`/`diagnose`. `verify`, `doctor`, and global `--output json|text` remain out of scope (A-02/A-08/A-19).
  - Files touched: `apps/renzu/src/report.rs`, `apps/renzu/src/compare.rs`, `apps/renzu/src/diagnose.rs`, `apps/renzu/src/lib.rs`, `apps/renzu/src/telemetry.rs`, `apps/renzu/tests/cli.rs`, `README.md`, `docs/cli-report-contract.md`, `docs/decisions/0011-cli-report-contract.md`, `docs/FEATURES.md`. The CLI lives in `lib.rs`; there is no `cli.rs`.
  - Dependencies: A-01 recommended (compatibility expectations).
  - Acceptance criteria: schema version field and compatibility rules documented; exit codes documented; JSON/text output stable and tested (including failure/unknown-run paths); existing report readers updated or explicitly versioned.
  - Verification evidence (2026-12-17): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (all unit, CLI integration, and E2E-crate tests; 0 failed); `./scripts/ci-local.sh` passed including Collector validation and all E2E scripts. Squashed to `4801469` and merged `--no-ff` to local `develop` as `fbffdf4`; not pushed. Maintainer confirmed `DONE` 2026-12-18.

- [ ] **A-05: Release artifacts (maintainer-approved). [PROPOSED] [PLANNED]**
  - Goal: reproducible CLI binaries plus checksums; container image publish workflow; release notes/checklist. No version bump/tag beyond explicit approval.
  - Files to touch: `.github/workflows/release.yml`, `README.md`, `docs/runbooks/release.md` or release checklist doc, `docs/decisions/` (only if a release-policy decision is needed).
  - Dependencies: A-04, A-14 (version output), A-13 (checklist) recommended; explicit maintainer approval required for any publish/tag/release action.
  - Acceptance criteria: a clean machine can install/run the documented quickstart from released artifacts; checksums generated; workflow pinned and documented; no version/tag bump performed without approval.

- [x] **A-06: Docs for the real user path. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: 5-minute quickstart, "investigate an incident", troubleshooting, and "what this is / is not".
  - Files to touch: `README.md`, `docs/runbooks/quickstart.md`, `docs/runbooks/investigate-incident.md`, `docs/runbooks/troubleshooting.md` (coordinate with A-25), `docs/LIMITATIONS.md`.
  - Dependencies: A-01, A-03, A-09/A-24 (known-good demo path) for accuracy.
  - Acceptance criteria: docs cover the real user path end-to-end; commands match actual CLI; "is / is not" and limitations are explicit; no planned behavior presented as working.
  - Verification evidence (2027-01-01): merged to `develop` (`074c206`, `cac4ee3`); README and `docs/runbooks/{quickstart,investigate-incident,troubleshooting}.md` document `renzu up`/`doctor`/`verify`/`smoke`, `status --output json`, `report list`/`prune`, `init`, `completions`, and `scripts/demo.sh`; `docs/LIMITATIONS.md` and `docs/competitive-positioning.md` state what Renzu is/is not. Documentation-only change; `cargo fmt --all -- --check` passes and documented commands were cross-checked against CLI help and `scripts/`.

- [x] **A-07: Configuration contract cleanup. [APPROVED] [DONE — confirmed 2026-12-18; merged to `develop`/`origin/develop` as `aa7f462`]**
  - Goal: make `renzu config` the single documented source of truth; validate inputs; keep secrets redacted; document precedence.
  - Files touched: `apps/renzu/src/config.rs`, `apps/renzu/src/lib.rs`, `apps/renzu/src/report.rs`, `apps/renzu/src/compare.rs`, `apps/renzu/src/diagnose.rs`, `apps/renzu/src/sli.rs`, `apps/renzu/src/slo.rs`, `apps/renzu/src/profile.rs`, `apps/renzu/src/grafana.rs`, `apps/renzu/src/loadgen.rs`, `apps/renzu/src/overhead.rs`, `apps/renzu/src/scenarios/runner.rs`, `apps/renzu/tests/cli.rs`, `README.md`, `.env.example`, `docs/cli-report-contract.md`, `docs/decisions/0012-config-contract.md`, `docs/FEATURES.md`. The CLI lives in `lib.rs`; there is no `cli.rs`.
  - Dependencies: A-01 recommended (supported env/workflow); A-14 supplies the version output extended with config schema version.
  - Acceptance criteria: `Config` is the single source of truth for CLI-owned settings; precedence is command flag (where supported) > `RENZU_*` > config file > defaults; `--config` and lifecycle `--target` participate in resolution before the target overlay is loaded; invalid config fails with actionable errors before handlers; secrets are redacted; telemetry startup remains a documented exception; `version` ignores config loading.
  - Verification evidence (2026-12-17): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (141 unit tests, 42 CLI integration tests, plus remaining workspace/E2E-crate tests; 0 failed). An earlier full `./scripts/ci-local.sh` run passed, including Collector validation and all four E2E scripts. After the final lifecycle `--target` change, two full reruns passed the deterministic checks and early E2E scripts but failed on timing-sensitive incident-journey assertions (p95 delta threshold once, faulted trace topology twice). Config schema version is 1. Merged `--no-ff` to `develop` as `aa7f462` and pushed to `origin/develop`; maintainer confirmed `DONE` 2026-12-18.

- [x] **A-08: `renzu doctor` preflight. [APPROVED] [DONE — confirmed 2026-12-18; merged to `develop`/`origin/develop` as `459b013`]**
  - Goal: check Docker/Compose availability, required ports, config validity, and writable reports dir; print actionable fixes in text or JSON.
  - Files to touch: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs`), `apps/renzu/src/doctor.rs` (new module), `apps/renzu/src/config.rs` (actionable error hints), `apps/renzu/tests/cli.rs`, `README.md`, `docs/runbooks/troubleshooting.md` (new), `docs/cli-report-contract.md`, `docs/FEATURES.md`.
  - Dependencies: A-07 (config validation/source of truth) — merged to `develop` as `aa7f462`.
  - Acceptance criteria: command exits 0 when all checks pass, 1 when a prerequisite fails, 2 for config/usage errors; each check names the problem and a concrete fix; `doctor --json` uses its own v1 schema envelope; invalid config produces a doctor-specific stderr diagnostic and no stdout result; no secret values printed. A-15 retains version/port-owner/missing-key/deeper-writability detail.
  - Verification evidence (2026-12-17): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (146 unit tests, 46 CLI integration tests, plus remaining workspace/E2E-crate tests; 0 failed). Manual `doctor` text and `doctor --json` output inspected on a local machine with Docker available. First `./scripts/ci-local.sh` run passed deterministic checks and E2E through metrics/report, then failed the timing-sensitive faulted-workload trace-topology assertion in incident-journey E2E; a clean rerun passed all checks including incident journey. Merged `--no-ff` to `develop` as `459b013` and pushed to `origin/develop`; maintainer confirmed `DONE` 2026-12-18.

- [x] **A-09: One known-good demo path. [APPROVED] [DONE — confirmed 2026-12-18; squashed into `develop`]**
  - Goal: a single documented command flow that produces a deterministic "incident -> evidence -> report" walkthrough (baseline + fault + compare/diagnose/report).
  - Files touched: `README.md`, `docs/runbooks/quickstart.md`, `docs/runbooks/investigate-incident.md` (new), `docs/FEATURES.md`, `TODO.md`; script references only, no executable demo script.
  - Dependencies: A-03, A-10 for failure messaging — merged; existing `scripts/e2e-incident-journey.sh` is the proof baseline. Overlap note: kept as documented flow; A-24 owns the executable script.
  - Acceptance criteria: clean checkout can follow without reading source; flow produces baseline/fault evidence, compare/diagnose/report artifacts, and cleanup guidance; expected output markers documented.
  - Verification evidence (2026-12-18): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (23 gateway, 27 gateway integration, 12 orders, 3 orders integration, 149 renzu unit, 46 CLI integration, 1 E2E-crate test; 0 failed). Markdown links and command markers were cross-checked against CLI help, `scripts/e2e-incident-journey.sh`, and source renderers. After disk cleanup and the E2E trace-search fix, `./scripts/ci-local.sh` passed end-to-end (`==> all checks passed`), including the incident journey (p95 delta 199.2 ms and gateway/orders topology). Maintainer confirmed `DONE` 2026-12-18.

- [x] **A-10: Failure UX polish. [APPROVED] [DONE — confirmed 2026-12-18; merged to `develop`/`origin/develop` as `8c685ac`]**
  - Goal: clear errors for missing stack, unhealthy dependency, unreachable OTLP/Tempo/Prometheus/Loki, port conflicts, and invalid config.
  - Files touched: `apps/renzu/src/lib.rs` (CLI lives here), `apps/renzu/src/loadgen.rs`, `apps/renzu/src/scenarios/runner.rs`, `apps/renzu/tests/cli.rs`, `docs/runbooks/troubleshooting.md`, `docs/cli-report-contract.md`, `docs/FEATURES.md`, `TODO.md`.
  - Dependencies: A-04 (exit-code/error categories), A-07 (config errors) — merged.
  - Acceptance criteria: key failure paths return actionable messages and stable exit codes; no panics for expected operator errors; tests cover representative failures.
  - Verification evidence (2026-12-18): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (149 renzu unit tests, 46 CLI integration tests, plus remaining workspace/E2E-crate tests; 0 failed). An earlier `./scripts/ci-local.sh` reached the incident journey but failed there because Tempo could not start: `failed to create store: mkdir /var/tempo/traces: no space left on device`; `df -h /` showed 45G/46G used. After disk cleanup and the E2E trace-search fix, a full `./scripts/ci-local.sh` rerun passed end-to-end (`==> all checks passed`). Merged `--no-ff` to `develop` and pushed to `origin/develop` as `8c685ac`; maintainer confirmed `DONE` 2026-12-18.

- [ ] **A-11: Install/run packaging. [PROPOSED] [PLANNED]**
  - Goal: document supported install paths (`cargo install --path ...` / release binary) and verify the quickstart from a clean machine.
  - Files to touch: `README.md`, `docs/runbooks/quickstart.md`, support-matrix doc/section (if added), `.github/workflows/release.yml` (only if artifact naming/usage changes).
  - Dependencies: A-01 (supported env), A-03, A-05 (for release-binary path).
  - Acceptance criteria: install plus quickstart steps are reproducible; no hidden local assumptions; supported vs best-effort platforms stated.

- [ ] **A-12: Observability contract doc. [PROPOSED] [PLANNED]**
  - Goal: document emitted signals (metric/span/log names, key attributes/labels), correlation guarantees, and known limits.
  - Files to touch: `docs/observability-contract.md` (name TBD), `README.md` (link), references to `deploy/` and app instrumentation as needed.
  - Dependencies: A-01; align with existing behavior/tests. Overlap note: merge target with A-26 if you prefer one task.
  - Acceptance criteria: a user can tell what to query and what is/not guaranteed; names/attributes match code and tests; known limits called out.

- [ ] **A-13: Release readiness checklist (maintainer-approved). [PROPOSED] [PLANNED]**
  - Goal: changelog template, release checklist, artifact/checksum verification steps, and rollback notes. No version/tag bump without approval.
  - Files to touch: `CHANGELOG.md` (template, if approved), `docs/runbooks/release.md` or release checklist doc, `.github/workflows/release.yml` (reference/align), `CONTRIBUTING.md`.
  - Dependencies: A-05.
  - Acceptance criteria: a maintainer can cut the next approved release without ad-hoc steps; checklist includes verification/rollback; no release/tag bump performed.

- [x] **A-14: `renzu version` / `--version`. [APPROVED] [DONE — confirmed 2026-12-18; merged to local `develop` as `dab89d2`]**
  - Goal: print CLI version, build metadata (when available), and report/config schema version. A-14 shipped without a config schema version because none existed yet; A-07 adds `config_schema_version` additively.
  - Files touched: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs`), `apps/renzu/tests/cli.rs`, `README.md`, `docs/cli-report-contract.md`, `docs/FEATURES.md`. No `build.rs`; compile-time `RENZU_BUILD_METADATA` uses `option_env!`.
  - Dependencies: A-04 (schema version names/values) — merged to `develop`.
  - Acceptance criteria: stable text/JSON output; tested; no panic when build metadata absent. Used the A-04 per-command `--json` pattern; no global `--output` (A-19).
  - Verification evidence (2026-12-17): `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets -- -D warnings` passed; `cargo test --workspace` passed (35 CLI integration tests, all unit and E2E-crate tests; 0 failed). Squashed to `56e3f9b` and merged `--no-ff` to local `develop` as `dab89d2`; not pushed. Maintainer confirmed `DONE` 2026-12-18.

- [x] **A-15: `renzu doctor` prerequisite detail. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: extend A-08 with Docker/Compose versions, port collisions, missing `.env`/config keys, and writable `reports/` checks.
  - Files to touch: `apps/renzu/src/doctor.rs`, `apps/renzu/tests/cli.rs` (indirectly via existing doctor tests), `docs/runbooks/troubleshooting.md`, `docs/FEATURES.md`, `TODO.md`. Did not modify `config.rs` — reads resolved `Config` fields only.
  - Dependencies: A-08, A-07 — all merged.
  - Acceptance criteria: each failure includes a concrete fix; version/collision/missing-key checks are covered by tests where practical. Doctor output schema unchanged (v1).
  - Verification evidence (2027-01-01): merged to `develop` as `9faedd4` (`e880cb2`); `apps/renzu/src/doctor.rs` implements Docker/Compose version reporting, port-owner lookup via `/proc`, optional config key enumeration, and deep reports-dir writability probes with concrete `fix:` hints; schema remains v1. `cargo fmt`, `cargo clippy -D warnings`, and `cargo test --workspace` pass (306 tests, 0 failed), including doctor text/JSON and unwritable-reports-dir tests.

- [x] **A-16: `renzu init`. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: generate `.env`/config skeleton safely (no overwrite unless `--force`), with local-only defaults and secret-handling guidance.
  - Files to touch: `apps/renzu/Cargo.toml`, `apps/renzu/src/lib.rs` (the CLI lives here; no `cli.rs`/`main.rs` split), `apps/renzu/src/init.rs` (new module), `apps/renzu/tests/cli.rs`, `README.md`. No new crate dependency beyond `rand` already used by `ensure_env_file`.
  - Dependencies: A-07 (config contract/defaults).
  - Acceptance criteria: idempotent; refuses to overwrite existing files without `--force`; never prints secrets; generated files are local-only documented; tests cover existing-file and force behavior.
  - Verification evidence (2027-01-01): merged to `develop` as `7b4f1bc` (`d2dc24f`); `apps/renzu/src/init.rs` generates `renzu.json` (schema v1) and git-ignored `.env` (mode 0600, random local credentials), skips existing files unless `--force`, and never prints secrets; README documents local-only usage. `cargo fmt`, `cargo clippy -D warnings`, and `cargo test --workspace` pass (306 tests, 0 failed).

- [ ] **A-17: `renzu reset` / cleanup. [PROPOSED] [PLANNED]**
  - Goal: safe teardown plus explicit flags for volume/report cleanup (destructive actions opt-in).
  - Files to touch: `apps/renzu/src/cli.rs`, `apps/renzu/src/main.rs`, `apps/renzu/src/` (new reset module), `apps/renzu/tests/cli.rs`, `README.md`, `docs/runbooks/troubleshooting.md`.
  - Dependencies: A-03 (lifecycle semantics), A-07.
  - Acceptance criteria: no data loss by default; destructive actions require explicit flag/confirmation; clear warnings and docs; tests cover default-safe behavior.

- [x] **A-18: Report lifecycle. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: `renzu report list` (and optional prune/filter by age/scenario) with stable run metadata.
  - Files to touch: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs`), `apps/renzu/src/report.rs`, `apps/renzu/tests/cli.rs`, `README.md`, `docs/cli-report-contract.md`, `docs/FEATURES.md`, `TODO.md`. Refactored `renzu report` into `renzu report show/list/prune` subcommands.
  - Dependencies: A-04 (report schema/metadata stability).
  - Acceptance criteria: users can locate runs without manual file spelunking; list output is stable/machine-readable; any prune/filter is opt-in and tested; no silent deletion. `--force` required for actual deletion; defaults to dry-run.
  - Verification evidence (2027-01-01): merged to `develop` as `aea9528` (`235bac8`); `renzu report show/list/prune` implemented with a v1 `report list --json` envelope, `--scenario`/`--older-than`/`--all` filters, dry-run default, and `--force` required for deletion; README and `docs/cli-report-contract.md` updated. `cargo fmt`, `cargo clippy -D warnings`, and `cargo test --workspace` pass (306 tests, 0 failed).

- [x] **A-19: Machine-readable output. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: `--output json|text` for `status`, `report`, `compare`, `diagnose`, `verify`, and `doctor`.
  - Files to touch: `apps/renzu/src/lib.rs` (the CLI lives here; there is no `cli.rs` or `main.rs` subcommand split), `apps/renzu/tests/cli.rs`, `README.md`, `docs/cli-report-contract.md`, `docs/FEATURES.md`, `TODO.md`.
  - Dependencies: A-04 (schema/exit codes); A-02/A-08 for those command surfaces.
  - Acceptance criteria: documented schema/exit codes; snapshot/golden-style tests for JSON and text; stdout/stderr separation defined.
  - Verification evidence (2027-01-01): global `--output json|text` in `apps/renzu/src/lib.rs` is authoritative over per-command `--json` via `effective_json` for `status`, `report`, `compare`, `diagnose`, `verify`, and `doctor`; `status --output json` uses the CLI output schema v1 envelope; stdout/stderr separation and exit codes documented in README and `docs/cli-report-contract.md`. `output_json_for_doctor`, `output_json_for_verify`, and invalid `--output` exit-2 tests pass; full workspace checks pass (306 tests, 0 failed).

- [x] **A-20: `renzu smoke`. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: fast confidence check (stack ready plus one traced request plus one metric/log proof).
  - Files to touch: `apps/renzu/src/cli.rs`, `apps/renzu/src/main.rs`, `apps/renzu/src/` (new smoke module), `apps/renzu/tests/cli.rs`, `README.md`.
  - Dependencies: A-02 (shares proof primitives), A-04/A-19 (output/exit contract).
  - Acceptance criteria: faster than full verify; clear pass/fail; bounded timeout; actionable diagnostics.
  - Verification evidence (2027-01-01): `apps/renzu/src/smoke.rs` implements stack readiness, one traced request, and one Prometheus metric probe with `SMOKE_OUTPUT_SCHEMA_VERSION` v1 envelope and exit codes 0/1/2; documented in README and `docs/cli-report-contract.md`. CLI tests `smoke_output_ok_when_all_checks_pass`, `smoke_json_output_has_versioned_envelope`, `smoke_checks_fail_when_stack_down`, and `smoke with non-local target should exit 2` pass; full workspace checks pass (306 tests, 0 failed).

- [x] **A-21: Shell completions. [APPROVED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: generate bash/zsh/fish completions.
  - Files to touch: `apps/renzu/Cargo.toml`, `apps/renzu/src/lib.rs` (the CLI lives here; no `cli.rs` or `main.rs` subcommand split), `apps/renzu/tests/cli.rs`, `README.md`, `docs/FEATURES.md`, `TODO.md`. Added `clap_complete` dependency.
  - Dependencies: stable command/flag surface (A-04/A-19/A-14 influence).
  - Acceptance criteria: documented install for bash/zsh/fish; generation command tested/smoke-tested. `renzu completions <shell>` exits 0 on valid shell, exit 2 on invalid shell.
  - Verification evidence (2027-01-01): merged to `develop` as `4c0918f` (`7fc9151`); `clap_complete` workspace dependency added; install instructions for bash/zsh/fish in README. CLI tests `completions_bash_emits_script`, `completions_zsh_emits_script`, `completions_fish_emits_script`, and `completions_unknown_shell_exits_two` pass; full workspace checks pass (306 tests, 0 failed).

- [ ] **A-22: Scenario catalog doc. [PROPOSED] [PLANNED]**
  - Goal: for each built-in scenario document purpose, trigger, expected signals, blast radius, cleanup, and verification query.
  - Files to touch: `docs/scenarios/README.md` (or per-scenario docs), `README.md` link, scenario definitions under `scenarios/` and/or scenario code references.
  - Dependencies: A-12/A-26 (signal names/queries) recommended; A-23 for validation rules.
  - Acceptance criteria: every built-in scenario has the required fields; commands/queries match actual behavior.

- [ ] **A-23: Scenario validation. [PROPOSED] [PLANNED]**
  - Goal: validate scenario inputs/definitions before run; reject unknown/unsafe values with actionable errors.
  - Files to touch: `apps/renzu/src/scenario.rs` (or equivalent), `apps/renzu/src/cli.rs`, scenario definition files, `apps/renzu/tests/cli.rs`.
  - Dependencies: A-07 (input validation patterns) recommended.
  - Acceptance criteria: fails fast before side effects; unknown/unsafe values rejected; no arbitrary shell execution; tests cover invalid input paths.

- [x] **A-24: Known-good demo script. [PROPOSED] [DONE — proposed 2027-01-02; pending maintainer confirmation]**
  - Goal: `scripts/demo.sh` runs baseline → fault → compare → diagnose → report flow with stable output markers.
  - Files touched: `scripts/demo.sh` (new), `compose.yaml` (gateway database URL interpolation), `README.md`, `docs/FEATURES.md`, `TODO.md`. Not wired into `scripts/ci-local.sh` (owns its own up/down lifecycle; E2E incident journey covers CI automation).
  - Dependencies: A-03, A-04, A-09, A-10 — all merged.
  - Acceptance criteria: clean checkout can run without reading source; markers include `run id:` lines, p95 delta >= 150 ms, positive compare delta, `completion: Complete` reports, fault cleanup verified, stack torn down on exit.
  - Verification evidence (2027-01-02): full `./scripts/demo.sh` E2E passed on `fix/demo-report-subcommand` (branch from `develop` at `659a174`) after approved host changes: removed broken `registry-mirrors` from `/etc/docker/daemon.json` and restarted Docker; temporarily stopped host `postgresql.service` to free `127.0.0.1:5432` and restored it afterward. Three real defects were fixed during E2E: `scripts/demo.sh` called the pre-A-18 `renzu report <id>` instead of `report show <id>`; its `completion: Complete` grep assumed single-space spacing while `report::render_text` aligns columns; and `compose.yaml` hardcoded `postgres://renzu:renzu@postgres:5432/renzu` for the gateway while postgres used `${RENZU_DB_USER}`/`${RENZU_DB_PASSWORD}` from `.env`. Final run: pre-fault `/ready` 3.2 ms, baseline p95 5.2 ms, faulted p95 206.7 ms, delta 201.5 ms, positive compare delta, diagnose hypotheses, both reports Complete, `/ready` restored to 1.8 ms, `PASS: demo complete`, stack torn down (no containers left). `bash -n scripts/demo.sh`, `docker compose config --quiet`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass.

- [ ] **A-25: Troubleshooting runbook. [PROPOSED] [PLANNED]**
  - Goal: symptom -> check -> fix for ports, missing env, collector down, no traces, Loki labels, stale volumes, permission issues.
  - Files to touch: `docs/runbooks/troubleshooting.md`, `README.md` (link).
  - Dependencies: A-06, A-08/A-10 (diagnostics wording).
  - Acceptance criteria: each symptom has check + fix; commands/paths are accurate; covers common local failure modes.

- [ ] **A-26: Observability contract. [PROPOSED] [PLANNED]**
  - Goal: publish metric/span/log names, required attributes/labels, correlation fields, and what is not guaranteed.
  - Files to touch: `docs/observability-contract.md` (same target as A-12; confirm), `README.md`.
  - Dependencies: A-12 (merge/avoid duplication), A-27 for enforcement.
  - Acceptance criteria: docs match tests and emitted telemetry; guarantees/non-guarantees explicit.

- [ ] **A-27: Signal contract tests. [PROPOSED] [PLANNED]**
  - Goal: tests guarding required telemetry names/attributes/correlation fields.
  - Files to touch: `apps/gateway/tests/`, `apps/orders/tests/`, `apps/renzu/tests/` or e2e scripts as appropriate, `docs/observability-contract.md` (reference).
  - Dependencies: A-12/A-26 (contract defined).
  - Acceptance criteria: breaking signal changes fail CI/local test lane; tests assert required names/attributes/correlation fields only (no brittle overfit).

- [x] **A-28: CLI UX golden tests. [PROPOSED] [DONE — proposed 2027-01-01; pending maintainer confirmation]**
  - Goal: snapshot/golden tests for help, key errors, and report/compare text output.
  - Files touched: `apps/renzu/tests/golden.rs` (new), `apps/renzu/tests/golden/*.txt` (13 new snapshots), `docs/FEATURES.md`, `TODO.md`. The CLI lives in `apps/renzu/src/lib.rs`; no help-text source change was needed.
  - Dependencies: A-04, A-19, A-10.
  - Acceptance criteria: UX regressions are visible in tests; snapshots are deterministic (normalize timestamps/IDs where needed).
  - Verification evidence (2027-01-01): 13 golden tests pass via `cargo test -p renzu --test golden`, asserting verbatim stdout/stderr and exit codes for `--help`, `report --help`, `scenario list`, unknown subcommand/argument/`--output`/config errors, unknown run id, and `report show`, `report list`, `compare` (text and `--json`), and `diagnose` text output. Test fixtures use fixed run IDs and timestamps; only the per-test temp directory is normalized to `<DIR>`. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass (319 tests, 0 failed).

- [x] **A-29: Sample report fixtures. [PROPOSED] [DONE — proposed 2027-01-02; pending maintainer confirmation]**
  - Goal: checked-in anonymized sample report JSON used by docs/tests.
  - Files touched: `docs/examples/README.md`, `docs/examples/reports/baseline-complete.v1.json`, `docs/examples/reports/db-latency-complete.v1.json`, `docs/examples/reports/interrupted-incomplete.v1.json`, `apps/renzu/src/report.rs` (tests), `docs/cli-report-contract.md`, `docs/FEATURES.md`, `TODO.md`.
  - Dependencies: A-04 (schema version/stability).
  - Acceptance criteria: fixtures are anonymized/redacted; schema/examples stay in sync with tests; no secrets or host-specific sensitive data.
  - Verification evidence (2027-01-02): 3 synthetic schema-v1 fixtures added (complete baseline, complete db-latency with telemetry refs/SLO fields, incomplete interrupted with warnings/SLO fields omitted). New tests in `apps/renzu/src/report.rs` parse each fixture, assert `REPORT_SCHEMA_VERSION == 1` and expected status, read them through `report::read_report` from a temp `reports_dir`, and reject forbidden/host-specific markers. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass (321 tests: gateway 23+27, orders 12+3, renzu 168+74+13, e2e 1).

## Later phases (unchanged backlog, still proposed)

- Phase 2 (B-01..B-20): CI observability test harness — blocked on Phase 1 value proof and explicit approval.
- Phase 3 (C-01..C-05): platform direction — blocked; revisit PRD non-goals before any start.
- Quality/Security/Telemetry/Perf/Ops/Docs guardrails (S-*, T-*, L-*, D-*, O-*, R-*, G-*, E-*, X-*, P-*, M-*, N-*, Y-*, Z-*, Q-*) remain proposed in prior backlog context; re-add/triage after A-task approval if you want them in the active backlog.
