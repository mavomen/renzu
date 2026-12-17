# ADR-0012: CLI configuration contract

**Status:** Accepted  
**Deciders:** Renzu maintainer  
**Date:** 2026-12-17

## Context

CLI settings were read in several places at different times: `config.rs`
resolved some `RENZU_*` variables, orchestration read `RENZU_COMPOSE_FILE`
directly, scenario and load-test code read the fault token and TTL directly,
and report/Grafana helpers read backend URLs directly. This made precedence
hard to document, allowed invalid values to fail late, and meant
`renzu config validate` did not describe the values a command would actually
use. A-07 requires one documented source of truth for CLI-owned settings and a
deliberate config schema version after A-14 omitted one.

## Decision

1. `Config` is the single resolved source of truth for CLI-owned settings.
   `Config::load` resolves defaults, the base config file, the
   target-specific overlay, environment variables, and CLI flags in that order
   (lowest to highest precedence), then validates before returning.
2. The config file path is selected by global `--config <path>`, then
   `RENZU_CONFIG_FILE`, then `renzu.json` in the current working directory. A
   missing default file is allowed; a missing explicitly named file is an
   error. Lifecycle `--target` participates in target resolution before the
   target-specific overlay is loaded, so it overrides `RENZU_TARGET` and the
   config file.
3. `CONFIG_SCHEMA_VERSION = 1` is public and reported by
   `renzu config validate` and `renzu version --json`. It is independent of the
   on-disk report and CLI output schema versions.
4. An unset `fault_ttl_seconds` remains `None` in `Config`. The runner derives
   300 seconds for a standalone scenario and workload duration plus 60 seconds,
   capped at 3600, for a load test. This preserves prior behavior without
   presenting a derived value as configured.
5. `version` and clap's `--version`/`-V` never load configuration. All other
   commands load and validate configuration before dispatch; a config error
   exits 2 with an actionable message and no stdout result.
6. Secret values are redacted in `renzu config validate`. `fault_api_token`
   and `grafana_password` are never printed in cleartext.
7. Telemetry initialization is a documented exception: the CLI installs the
   tracing subscriber before parsing the command, so `RENZU_ENVIRONMENT` and
   `RENZU_LOG_LEVEL` are read directly there. Every CLI feature after startup
   uses `Config`.

## Rationale

- Resolving once at startup prevents inconsistent values between handlers and
  makes validation errors early and uniform.
- Keeping the config schema version separate follows ADR-0011: artifacts that
  evolve independently must not share a version number.
- Deriving the TTL at the point of use preserves the existing safety bound and
  keeps `config validate` truthful about what was explicitly configured.
- `version` is metadata about the binary, not a command that needs a working
  configuration, so it must remain usable during config troubleshooting.

## Consequences

- Modules no longer read `RENZU_*` CLI settings directly, except telemetry
  startup as recorded above. New CLI settings must be added to `Config` rather
  than read ad hoc.
- Invalid configuration fails before any handler runs, including `report` and
  `compare`; command-specific validation remains for command arguments and
  report files.
- `renzu.json` and `RENZU_CONFIG_FILE` values continue to work, but
  `--config` now provides an explicit CLI override.
- `.env.example` leaves `RENZU_CONFIG_FILE` and
  `RENZU_FAULT_TTL_SECONDS` unset so copying it does not turn optional defaults
  into explicit overrides.

## Alternatives considered

- **Keep reading environment variables in each module:** rejected because it
  makes precedence incidental and prevents a reliable `config validate` output.
- **Store derived TTL in `Config`:** rejected because it would conflate an
  explicit operator choice with a workload-dependent derivation and make the
  displayed config inaccurate.
- **Load config for `version` too:** rejected because version output must work
  with a missing or malformed config file.
- **Introduce a JSON Schema file:** rejected for the current contract; the
  documented field list, deny-unknown-fields deserialization, and validation
  tests cover v1 without adding a generated artifact.

## Related

- ADR-0011: CLI and report contract versioning.
- `docs/cli-report-contract.md` — combined CLI, report, and config version
  contract.
- `README.md` — CLI workflow and configuration precedence.
- `docs/FEATURES.md` — A-07 status in Phase 1.
