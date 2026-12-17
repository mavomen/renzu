# ADR-0011: CLI and report contract versioning

**Status:** Accepted  
**Deciders:** Renzu maintainer  
**Date:** 2026-12-17

## Context

Reports written by `renzu load-test` already carry a private
`schema_version` of 1, and both E2E proof scripts assert that value. The CLI
output surface was inconsistent: `renzu report` always printed JSON,
`renzu compare` printed only a text table, and `renzu diagnose --json` emitted
an unversioned object. A successful command also wrote a structured startup log
line to stdout, so stdout was not reliably parseable. A-04 requires a stable,
versioned contract for report files and for the three report-reading commands
without taking over the later A-19 global `--output json|text` surface.

## Decision

1. Keep the on-disk report schema at version 1. Expose it as a public
   `REPORT_SCHEMA_VERSION` and reject any other version on read with an
   actionable error that names the file, the received version, and the supported
   version.
2. Version CLI JSON output independently with `CLI_OUTPUT_SCHEMA_VERSION = 1`.
   `compare --json` and `diagnose --json` carry this value; `report --json`
   carries the report file's own `schema_version`.
3. `report`, `compare`, and `diagnose` print deterministic text by default and
   emit stable JSON with a per-command `--json` flag.
4. Reserve stdout for command results and `--help`. Errors and structured
   warnings go to stderr; the CLI emits no startup log.
5. Stabilize exit codes at 0 (success), 2 (usage or config parse error), and 1
   (command failure). New failure paths return `CliError` and are mapped
   centrally by `CliError::exit_code()`.
6. Allow additive, backward-compatible fields within a version; require a new
   version and a written migration for breaking changes. Existing v1 files are
   never renumbered.

The full field list, compatibility rules, and stdout/stderr behavior are in
`docs/cli-report-contract.md`.

## Rationale

- The existing report files and E2E assertions are already effectively v1;
  renumbering them would break the proof scripts and provide no benefit.
- On-disk artifacts and CLI envelopes evolve at different rates, so sharing one
  version number would either force spurious bumps or hide real changes.
- Per-command `--json` solves the immediate machine-readability need without
  pre-empting A-19's global output flag or A-02/A-08 command surfaces.
- Removing the CLI startup log from stdout makes `--json` output parseable
  without adding a special suppression mode.

## Consequences

- The default `renzu report <id>` output changes from JSON to text. Callers that
  need JSON must pass `--json`; no in-repository script pipes `report` stdout.
- `diagnose --json` gains a `schema_version` field, which is additive for JSON
  consumers.
- CLI structured warnings move from stdout to stderr. The application services'
  own logging behavior is unchanged.
- Future breaking changes to either artifact require a version bump, dual-read
  support during migration, and updates to this ADR, the contract note, and the
  CLI tests.

## Alternatives considered

- **Reuse the report schema version for all JSON output:** rejected because it
  couples unrelated shapes and would require renumbering v1 files when only a
  CLI envelope changes.
- **Keep JSON as the default for `report`:** rejected because text is the
  documented human format for the other commands and mixing defaults is harder
  to document and test.
- **Filter the startup log per output mode:** rejected in favor of not emitting
  it at all; a CLI does not need a startup log on every invocation.
- **Typed read-error enum for all report consumers:** rejected for now because
  `read_report` has six callers unrelated to A-04; an `InvalidData` error with
  an actionable message is sufficient and keeps the change small.

## Related

- `docs/cli-report-contract.md` — field and compatibility contract.
- `README.md` — CLI workflow, output modes, and exit codes.
- `docs/PRD.md` — FR-07 diagnostic reports.
- `docs/FEATURES.md` — A-04 status in Phase 1.
