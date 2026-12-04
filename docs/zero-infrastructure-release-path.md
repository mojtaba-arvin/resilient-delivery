# Zero-cost local/self-hosted release path

This plan is designed for an open-source project that must be usable without a VPS, cloud account, public domain, paid subscription, or external DNS. The primary goal is a repeatable Docker Compose deployment on a developer workstation or self-managed server.

Local acceptance and external production acceptance are separate tracks. Completing Stages 0–4 can establish a local/self-hosted release; it does not prove that a public internet-facing deployment is production-ready.

## Cost and safety policy

- Keep this path at **zero additional infrastructure spend**.
- Do not provision paid cloud resources, register a domain, enable subscriptions, or incur usage charges for the local path.
- Generate test credentials locally; never commit secrets, private keys, tokens, or unredacted environment files.
- Use disposable data for destructive smoke/recovery tests.
- Do not expose the default loopback-only collector port directly to a LAN or the internet.

## No-checkout Linux workstation runner

The preferred owner-workstation path is a prebuilt, source-pinned Linux runner image in the private GHCR package. It contains the repository snapshot and the Node/pnpm, Rust/Cargo, audit, Docker CLI/Compose, and benchmark toolchain. The host needs Linux, Bash, curl, Docker Engine with access to `/var/run/docker.sock`, and a classic GitHub PAT with `public_repo` (or `repo`) plus `read:packages`. It does not need a repository clone, Node, pnpm, Rust, Cargo, GitHub CLI, or a host package manager.

Run from any directory:

```bash
export SOURCE_SHA='FULL_40_CHARACTER_MAIN_COMMIT_SHA'
export GH_TOKEN='YOUR_GITHUB_PAT'
export WORKSTATION_RUNNER_IMAGE="ghcr.io/mojtaba-arvin/resilient-delivery-workstation:sha-$SOURCE_SHA"
set -o pipefail
curl -fsSL "https://raw.githubusercontent.com/mojtaba-arvin/resilient-delivery/$SOURCE_SHA/scripts/workstation-readiness.sh" | bash
```

The launcher authenticates to private GHCR with an ephemeral Docker config, pulls the runner image, and executes the repository snapshot already baked into it. Stages 0, 1, and 3 write sanitized JSON receipts under `workstation-evidence/`; a uniquely tagged **draft prerelease** receives the evidence archive and checksum, and the runner comments on Issue #31. It never publishes a stable product release. The Docker socket gives the runner control over the host Docker daemon; run only the trusted project image.

To reproduce an exact image build, set `WORKSTATION_RUNNER_IMAGE` to its immutable `sha-<source-commit>` tag. The GHCR package is private by default. Never put the PAT in command-line arguments, files, receipts, or shell tracing.

The automatically executed GitHub-hosted preflight validates the no-checkout path but is explicitly not owner-hardware evidence. Stage 2 remains exact-head container CI evidence; this runner does not silently replace tenant-isolation or backup/restore acceptance.

For a complete owner-workstation rehearsal of Stages 0, 1, and 3, the preferred entry point is `bash scripts/workstation-readiness.sh`. It runs the individual procedures below, writes `workstation-baseline.json`, `workstation-compose-smoke.json`, and `workstation-benchmark.json` under the ignored `workstation-evidence/` directory, and removes its dedicated benchmark Compose project/volume on exit. Use the individual commands below when rerunning or diagnosing one stage. Stage 2 is reviewed from exact-head container CI evidence; it is not silently replaced by this script.

## Stage 0 — Reproducible source baseline

Run from a clean checkout of the exact candidate commit:

```sh
node scripts/workstation-baseline.mjs --run --output=workstation-baseline.json
```

This runs pnpm install/typecheck/tests/build, Rust fmt/Clippy/tests/release build, and a local Docker image build. The JSON receipt records the source SHA, OS/architecture, toolchain versions, command exit codes/durations, and local image ID. It does not retain raw shell output or credentials.

**Exit evidence:** successful receipt tied to the exact candidate SHA, with a clean worktree and all commands passing. A local image ID is not a registry digest.

## Stage 1 — Local Compose deployment and crash recovery

From the same clean checkout:

```sh
export COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"
COLLECTOR_BEARER_TOKEN="$COLLECTOR_BEARER_TOKEN" node scripts/compose-smoke.mjs > workstation-compose-smoke.json
```

The smoke script builds and starts a uniquely named disposable Compose project, verifies health/readiness, loopback-only collector and dashboard bindings, the dashboard static page and same-origin `/metrics` proxy (401 without a token, 200 with it), ingestion/metrics authentication, commit-before-202, idempotent replay/conflict, graceful restart persistence, and SIGKILL abrupt-stop recovery against the same collector container and volume. It removes only its own disposable project and named volume on exit.

Keep the JSON receipt; do not capture shell tracing or environment dumps. The test token is ephemeral and must not be added to Git.

**Exit evidence:** JSON result reports passed and lists all checks; candidate SHA and local image ID are recorded alongside it.

## Stage 2 — Tenant isolation and backup/restore

The supported tenant boundary is one collector process, one data volume, and one bearer credential per tenant. It is not shared-process multi-tenancy.

The required regression evidence is the container integration CI job, which starts two real collector containers with distinct volumes and credentials, verifies bidirectional cross-credential rejection and separate committed observations, and proves multi-token startup fails closed. It also exercises backup/restore with SHA-256 verification, UID/GID `10001:10001`, readiness, idempotency replay, and conflict rejection.

For an additional workstation rehearsal, use disposable volumes and test-only tokens:
1. Start two independent collector containers, each with a separate volume and token.
2. Submit one unique observation to each; verify each accepts its own token and returns 401 for the other tenant's token.
3. Verify metrics show only that tenant's own committed observation.
4. Verify a collector configured with multiple tenant tokens fails startup.
5. Stop one collector cleanly. Back up its DuckDB file with `scripts/backup-restore.mjs backup`, verify the SHA-256 sidecar, and restore to a clean path as UID/GID `10001:10001`.
6. Start a collector against the restored database; verify readiness, known idempotency replay (202), and conflicting-payload rejection (409).

A second directory or Docker volume on the same workstation is a restore rehearsal, **not** an independent disaster-recovery backup.

**Exit evidence:** passing container integration CI plus sanitized local receipts if the owner repeats the drill.

## Stage 3 — Workstation performance baseline

Start a dedicated local collector with a test-only token and high enough rate limits to measure storage/processing rather than the default rate limiter. Example using the checked-in Compose stack:

```sh
export COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"
export COLLECTOR_HOST_PORT=18080
export COLLECTOR_RATE_CAPACITY=10000
export COLLECTOR_RATE_PER_SECOND=10000
cleanup() { docker compose --project-name resilient-benchmark down --volumes; }
trap cleanup EXIT
docker compose --project-name resilient-benchmark up --build -d collector
COLLECTOR_DATABASE_PATH=/data/collector.duckdb node scripts/benchmark-collector.mjs \
  --url=http://127.0.0.1:18080/v1/telemetry/batches \
  --container="$(docker compose --project-name resilient-benchmark ps -q collector)" \
  --requests=100 --concurrency=8 --warmup=20 --trials=3 --pause-ms=5000 \
  > workstation-benchmark.json
docker compose --project-name resilient-benchmark down --volumes
```

Run the commands from the repository root. If a command fails, inspect the Compose project and clean up only that named project after preserving the receipt/diagnostics. Do not run this against a collector containing real data.

The benchmark requires authenticated metrics, the container resource source, and the DuckDB path inside the container. It records per-trial latencies/statuses, authenticated queue/counter snapshots, point-in-time CPU/memory, and database growth. It fails if any required measurement source is missing.

Interpret only HTTP 202 as committed throughput. Report 409, 429, 503, and transport failures separately. Record host hardware, OS/kernel, candidate SHA, local image ID, rate limits, warm-up, concurrency, request count and duration. Run at least three trials. These are workstation engineering measurements, not production capacity or an SLO.

**Exit evidence:** raw JSON for three or more trials and a short interpretation with environment limitations.

## Stage 4 — Runbook and local release review

Review and execute the relevant sections of:
- [README local Docker Compose quickstart](../README.md#run-locally-with-docker-compose)
- [Collector operations](../collector/README.md)
- [Backup, restore, and TLS deployment](backup-restore-tls.md)
- [Security threat model](security-threat-model.md)
- [Release readiness](release-readiness.md)

Confirm installation, configuration, secret generation, persistent storage, backup/restore, token rotation, retention, upgrade compatibility, resource limits, logs/privacy, optional TLS ingress, rollback, troubleshooting, and uninstall/cleanup are understandable to a new operator.

**Exit evidence:** completed local stages 0–3, exact-head required CI green, all runbooks reviewed, and a scoped local/self-hosted release decision. A local approval is not an external production approval.

## Optional Stage 5 — External production deployment

Only if an operator later chooses public/LAN exposure, prepare a separate proposal. Before any purchase, obtain explicit approval for provider, account, region, host/resource sizes, one-time/monthly cost, renewal terms, FQDN/DNS ownership, secret manager, independent encrypted backup destination, SLO/RTO/RPO, operational/on-call owner, and teardown plan.

Then perform real DNS/TLS/ingress verification, independent backup/restore, target-hardware expected/overload benchmarks, runtime security review, and rollback drill. Keep this track separate from the local release record.

No external infrastructure is required to use or release the local Docker Compose path.