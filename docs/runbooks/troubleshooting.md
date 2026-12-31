# Troubleshooting with `renzu doctor`

`renzu doctor` is a read-only local preflight. It checks prerequisites before
`renzu up` and prints a concrete fix for every problem it finds.

```bash
cargo run -p renzu -- doctor
cargo run -p renzu -- doctor --json
```

Text output is deterministic: one `[ok]`, `[fail]`, or `[skip]` line per check.
A failed check is followed by a `fix:` line. `doctor --json` emits a versioned
envelope with `schema_version`, `target`, `ok`, and `checks`; each check has
`name`, `status`, `detail`, and `fix`.

Exit codes follow the [CLI contract](../cli-report-contract.md):

| Code | Meaning |
|---:|---|
| 0 | No required check failed. |
| 1 | At least one prerequisite failed; see the `fix:` line. |
| 2 | Invalid config or usage error. The diagnostic goes to stderr and stdout stays empty. |

## Checks and fixes

| Check | Failure means | Fix |
|---|---|---|
| `config` | The resolved configuration is invalid. A config error is emitted before any other check runs. | Correct the named field in `renzu.json` or its `RENZU_*` variable. The `fix:` line names `--config <path>`, `RENZU_CONFIG_FILE`, or the field. Run `renzu config validate` for a redacted summary. |
| `docker` | `docker --version` is unavailable or failed. Detail includes the parsed Docker version when available. | Install Docker Engine with Compose V2. |
| `compose` | `docker compose version` failed. Detail includes the parsed Compose version when available. | Install the Docker Compose V2 plugin. |
| `docker daemon` | `docker info` cannot reach the daemon. | Start the Docker daemon and re-run doctor. |
| `port <n>` | A required loopback port is already bound. On Linux, detail includes the owning socket inode and process when discoverable through /proc. | Stop the conflicting process, or map a different host port in an untracked Compose override and pass it with `RENZU_COMPOSE_OVERRIDE=<file>`. See the [local infrastructure runbook](local-infrastructure.md). |
| `config keys` | Significant optional config keys (`fault_api_token`, `grafana_user`, `grafana_password`) are unset and running on defaults. Advisory only; does not fail doctor. | Set the named key in `renzu.json` or its `RENZU_*` environment variable. |
| `reports_dir` | The resolved reports directory, or its nearest existing ancestor, is not writable; or the path exists but is not a directory. | Set `RENZU_REPORTS_DIR` to a writable directory or fix permissions on the named path. |
| `reports_dir deep` | The reports directory exists but does not accept new entries. Advisory only when the directory does not exist yet. | Fix permissions on the reports directory or choose a writable path via `RENZU_REPORTS_DIR`. |

Required ports are `3000`, `3100`, `3200`, `4317`, `4318`, `4319`, `8080`,
`8081`, `9090`, `9464`, and `13133`. Host port `5432` is opt-in through
`compose.local.yaml` and is not checked. Port checks are advisory: a port that
is free during doctor can be taken before `renzu up`.

If the resolved target is not `local`, Docker, Compose, and port checks are
reported as one `skip` check. Doctor does not validate Kubernetes prerequisites;
that remains best-effort.

Doctor never prints `fault_api_token` or `grafana_password`. It does not create
the reports directory; when the directory is missing it probes the nearest
existing ancestor and reports that the directory will be created on first use.

## `renzu up` did not become ready

`renzu up` waits for a bounded readiness window and exits 1 when services are
not ready. The error names the services that were not ready and includes a fix.

Next steps:

1. Run `renzu doctor`.
2. Inspect logs: `docker compose -f compose.yaml -f compose.local.yaml logs <service>`.
3. Confirm `.env` exists (or let `renzu up` create it) and that you are using
   the local overlay for Grafana credentials.
4. If a port is in use, stop the conflicting process or pass an untracked
   Compose override with `--compose-file`.

## Actionable command failures

Commands report failures on stderr with a stable category and a concrete `fix:`
line. The categories are `usage error` (exit 2), `orchestration error` (exit 1),
and `internal error` (exit 1); doctor config errors remain the documented
`[fail] config:` form (exit 2).

| Failure | What the fix line tells you |
|---|---|
| Missing Docker/Compose or unreachable daemon | Install Compose V2, start the Docker daemon, or grant daemon access. |
| Port conflict during `renzu up` | Free the conflicting port or stop the process holding it, then run `renzu doctor` and retry. |
| Gateway, `/ready`, `/health`, `/db/health`, fault-control, or load-test endpoint unreachable | Confirm the local stack is running with `renzu status`, check the configured URL, and run `renzu doctor`. |
| Invalid config | Correct the named field or `RENZU_*` variable, or pass `--config <path>`. |
| Unknown command or flag | Run `renzu --help` for the supported commands and flags. |

`renzu load-test --url` selects the request target; the gateway health check is
performed against the resolved local target. A connection refusal at either
endpoint means the local stack is not ready, so no fault is enabled.
## Not yet covered

Docker/Compose version reporting is now included in the `docker` and `compose`
check details. Port ownership lookup is best-effort on Linux via /proc and is
reported in the `port <n>` check detail when discoverable. Missing optional
config keys (`fault_api_token`, `grafana_user`, `grafana_password`) are
reported as a skip check listing what runs on defaults.

Deeper writability checks beyond the reports-directory probe, and Kubernetes
prerequisite validation, remain for future work. `renzu verify` (A-02) covers
end-to-end proofs after the stack is running.
`renzu smoke` (A-20) is a faster confidence check: stack readiness, one traced
request, and one Prometheus metric probe. Use smoke for quick confidence after
`renzu up`; use verify for the full four-proof end-to-end proof.
