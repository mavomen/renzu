# Sample fixtures

This directory contains checked-in, synthetic fixtures used by documentation and
tests.

## Reports (`reports/`)

The JSON files in `reports/` are example `RunReport` v1 artifacts (the same shape
written to `<reports_dir>/<run-id>.json` by `renzu load-test`).

- `baseline-complete.v1.json` — completed baseline run.
- `db-latency-complete.v1.json` — completed `db-latency` run with synthetic
  telemetry references and optional SLO fields populated.
- `interrupted-incomplete.v1.json` — interrupted/incomplete run with warnings
  and optional SLO fields omitted.

Rules:

- Synthetic and anonymized: no secrets, credentials, tokens, usernames, real
  hostnames, or host-specific absolute paths.
- IDs and timestamps are fixed sample values, not from a real run.
- URLs use the generic local defaults (`127.0.0.1`) only.
- Schema version is `1` (`report::REPORT_SCHEMA_VERSION`). Keep these files in
  sync with the report schema and tests.
