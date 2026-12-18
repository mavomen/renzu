# Quickstart: local observability lab

This is the supported local-first path for Renzu v0.1 (Linux, Docker Engine with
Compose V2, and the pinned Rust toolchain). Renzu is a lab kit, not a production
platform.

## Prerequisites

- Docker Engine with the Compose V2 plugin (`docker compose`).
- Rust toolchain pinned by `rust-toolchain.toml`.
- Free loopback ports: `3000`, `3100`, `3200`, `4317`, `4318`, `4319`, `8080`,
  `8081`, `9090`, `9464`, `13133` (and `5432` only with the local overlay).

## 1. Check prerequisites

```bash
cargo run -p renzu -- doctor
```

`doctor` exits 0 when required checks pass, 1 when a prerequisite fails, and 2
for a config/usage error. Every failure includes a concrete fix. See
[troubleshooting.md](troubleshooting.md).

## 2. Start the stack

```bash
cargo run -p renzu -- up
```

`renzu up`:

- creates `.env` if missing (git-ignored, mode 0600, random local-only
  credentials); it never overwrites an existing `.env` and never prints secrets;
- runs `docker compose -f compose.yaml -f compose.local.yaml up -d` by default;
- waits for services to become ready (bounded; fails with an actionable message);
- prints next actions and local URLs on success.

Expected success markers:

```text
environment ready (target: local)
...
Grafana:  http://127.0.0.1:3000 (credentials from .env)
Gateway:  http://127.0.0.1:8080/health
...
Troubleshooting: renzu doctor
```

## 3. Generate traffic

```bash
curl -fsS http://127.0.0.1:8080/health
curl -fsS http://127.0.0.1:8080/order/demo-1
```

Open Grafana at `http://127.0.0.1:3000` using the credentials in `.env`
(`GF_SECURITY_ADMIN_USER` / `GF_SECURITY_ADMIN_PASSWORD`).

## 4. Run the incident walkthrough (optional)

```bash
cargo run -p renzu -- load-test --scenario baseline \
  --url http://127.0.0.1:8080/ready --duration 10 --rate 20
cargo run -p renzu -- load-test --scenario db-latency \
  --url http://127.0.0.1:8080/ready --duration 10 --rate 20
cargo run -p renzu -- compare <baseline-run-id> <db-latency-run-id>
cargo run -p renzu -- diagnose <db-latency-run-id>
```

See [investigate-incident.md](investigate-incident.md) for the full
marker-by-marker walkthrough, including fault-token setup and cleanup checks.

## 5. Tear down

```bash
cargo run -p renzu -- down
```

To remove named volumes, use the manual Compose fallback with `down -v`.

## Manual Compose fallback

```bash
cp .env.example .env
docker compose -f compose.yaml -f compose.local.yaml up -d
docker compose -f compose.yaml -f compose.local.yaml ps
docker compose -f compose.yaml -f compose.local.yaml down
```

For port conflicts, config errors, or startup failures, run `renzu doctor` and
see [troubleshooting.md](troubleshooting.md).
