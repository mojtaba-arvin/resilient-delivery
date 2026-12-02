# Zero-infrastructure path to release readiness

This plan assumes the project owner currently has **no VPS, cloud account, domain, or independent backup destination**. It deliberately starts with work that can be completed on a developer workstation without purchasing services.

This plan does not redefine the release gates in [release-readiness.md](release-readiness.md). Local exercises reduce deployment risk and prepare the evidence package; they do not count as proof of real DNS, public TLS, independent backup, or target-host operations.

## Cost and authorization policy

- Keep the initial work at **zero additional infrastructure spend**.
- Do not create paid cloud resources, register a domain, enable a paid subscription, or incur usage charges without explicit approval from the owner.
- Never put credentials, private keys, access tokens, or unredacted environment files in Git, issue comments, or chat.
- Do not publish a stable tag or claim production readiness based on local-only evidence.

## Stage 0 — Establish the local baseline

The supported workstation path uses a prebuilt Linux runner image in GHCR. It contains Node 22, pnpm 9, Rust 1.89, rustfmt, Clippy, cargo-audit, GitHub CLI, Docker CLI/Compose, and the native build dependencies. These are installed when the image is built and published by GitHub Actions—not on the operator's host.

Host requirements: Linux, Bash, Docker Engine with access to `/var/run/docker.sock`, a clean checkout of this repository, and `GH_TOKEN` (or `GITHUB_TOKEN`) with `contents:write` and `issues:write`. No host Node, pnpm, Rust, Cargo, GitHub CLI, OpenSSL, curl, or package manager is required. The Docker socket grants the runner control over the host Docker daemon; run only the published project image you trust.

After the [workstation-runner image](https://github.com/mojtaba-arvin/resilient-delivery/pkgs/container/resilient-delivery-workstation) is published and made public, run:

```bash
GH_TOKEN="$GH_TOKEN" bash scripts/workstation-readiness.sh
```

The host script only pulls and starts the prebuilt image. It mounts the current checkout at the same absolute path (needed for Compose bind mounts), passes the GitHub token only into the runner container, and does not install host packages. The runner executes Stage 0, Stage 1 and Stage 3, writes JSON receipts under `workstation-evidence/`, creates a **draft prerelease** named `workstation-evidence-<sha>-<timestamp>`, uploads a sanitized archive, and comments on Issue #31 with the link. It never creates or publishes a stable product release.

Use an immutable runner tag when reproducing a specific runner build:

```bash
WORKSTATION_RUNNER_IMAGE=ghcr.io/mojtaba-arvin/resilient-delivery-workstation:sha-<image-source-sha> \
  GH_TOKEN="$GH_TOKEN" bash scripts/workstation-readiness.sh
```

The package must be public for anonymous `docker pull`. The publishing workflow attempts to set GHCR visibility to public; if repository/package policy prevents that, an administrator must change the package visibility once in GitHub Packages settings. Do not place the PAT in command-line arguments, files, receipts, or shell tracing.

**Exit evidence:** `workstation-baseline.json`, `workstation-compose-smoke.json`, `workstation-benchmark.json`, runner image digest, source SHA, and the draft evidence release URL.

## Stage 1 — Local deployment rehearsal

Use the checked-in Docker/Compose deployment profile on the workstation. The repeatable smoke test builds and starts an isolated Compose project, then removes only that project's containers and named volumes on exit:

```sh
COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)" node scripts/compose-smoke.mjs
```

The script checks health and readiness, loopback-only port publication, ingestion and metrics authentication, commit-before-202 behavior, idempotent replay, conflict rejection, graceful restart persistence, and abrupt-stop recovery: it sends SIGKILL only to its uniquely named smoke-test collector container, starts that same container against the same disposable volume, then verifies readiness, idempotent replay (202), and conflicting-payload rejection (409). Its JSON output is safe to retain; do not capture shell tracing or environment dumps that could expose credentials.

For the full rehearsal:

1. Start one collector with a dedicated local data volume and a test-only bearer credential.
2. Verify health/readiness, authenticated ingestion, commit-before-202 behavior, metrics authentication, and graceful shutdown.
3. Run the smoke test locally to exercise both graceful restart and SIGKILL abrupt-stop recovery using disposable test data. The hosted CI version is regression coverage only; retain the local JSON receipt as the workstation rehearsal evidence.
4. Verify the collector's host port remains loopback-only and inspect the effective published ports.
5. Capture sanitized configuration and command output; redact credentials and local personal paths.

**Exit evidence:** a local deployment record tied to the candidate image digest. This is a rehearsal, not a target-environment deployment.

## Stage 2 — Local isolation and recovery rehearsal

1. Start two independent collector services, each with its own process, data volume, and test credential.
2. Prove credential A cannot access collector B and vice versa; verify stored observations remain separate.
3. Verify that configuring multiple tenant tokens in one collector fails closed.
4. Stop a collector cleanly, create a backup, verify its SHA-256, and restore into a fresh isolated volume with UID/GID `10001:10001`.
5. Verify readiness, expected records, idempotency replay, and conflicting-payload behavior after restore.
6. Keep the backup copy outside the source data directory. A second directory on the same workstation is only a rehearsal, not an independent backup destination.

**Exit evidence:** repeatable local isolation and restore results, with explicit limitations recorded.

## Stage 3 — Workstation performance baseline

Use the telemetry-enabled benchmark and fault-injection tooling after the collector is running with a dedicated test token and database. For a host-process collector, set `COLLECTOR_DATABASE_PATH` to its DuckDB file and pass its PID with `--pid`; for a containerized collector, pass `--container` and the database path as seen inside that container. Example (replace the database path and ensure the PID identifies only the dedicated test collector):

```sh
COLLECTOR_BEARER_TOKEN="$COLLECTOR_BEARER_TOKEN" COLLECTOR_DATABASE_PATH=/path/to/collector.duckdb node scripts/benchmark-collector.mjs --url=http://127.0.0.1:8080/v1/telemetry/batches --pid="$COLLECTOR_PID" --requests=30 --concurrency=4 --warmup=10 --trials=3 --pause-ms=15000 > workstation-benchmark.json
```

The receipt includes authenticated metrics snapshots, per-trial queue/counter deltas, process or container CPU/memory samples, and DuckDB size/growth. It redacts the configured database filesystem path. A missing metrics endpoint, database file, or resource source is a hard error; errors do not echo the configured path. Keep the token out of the receipt and do not capture shell tracing.

1. Record hardware, OS/kernel, container digest, storage path, limits, configuration, warm-up, duration, concurrency, and request count.
2. Agree provisional expected-load and overload profiles before running; label them as engineering assumptions until the actual target capacity is known.
3. Run multiple trials and retain the raw JSON receipt. Review p50/p95/p99, successfully committed events/sec, HTTP status distribution, CPU, memory, queue pressure/rejections, database growth, and recovery behavior. CPU/memory are point-in-time samples around each trial, not continuous profiling.
4. Include transport failures and 202/409/429/503 responses in the interpretation.
5. Do not market workstation results as production capacity or infer an SLO from a single run.

**Exit evidence:** repeatable baseline results and a documented target-capacity question list.

## Stage 4 — Prepare, but do not yet execute, the external deployment

Prepare these artifacts without provisioning anything:

- A minimal target topology: one service, volume, credential, and backup destination per tenant.
- A deployment runbook with ports, firewall rules, ingress, health checks, and rollback sequence.
- A secret-management and rotation procedure.
- A backup/restore and retention procedure.
- A benchmark plan and agreed SLO, RTO, and RPO.
- A security review checklist, on-call owner, alert thresholds, and incident contacts.
- A redacted evidence record based on [release-readiness.md](release-readiness.md).

**Exit evidence:** reviewed, executable runbooks with unresolved owner decisions clearly listed.

## Stage 5 — Smallest external pilot (requires owner approval)

Only after Stages 0–4 are complete, choose a low-cost provider and a real domain. Before any purchase, present the owner with the provider, exact resource sizes, region, expected monthly and one-time cost, renewal terms, and teardown procedure for approval.

Then:

1. Provision one small target host and a real DNS name.
2. Configure trusted TLS ingress and verify the certificate chain and renewal path.
3. Verify authenticated ingestion from a client outside the host.
4. Prove the single-tenant process/volume/credential boundary in the actual target topology.
5. Configure an encrypted backup destination independent of the host and perform a clean restore drill.
6. Run repeated expected-load and overload benchmarks on the target hardware.
7. Complete runtime security review and rollback rehearsal.
8. Attach evidence and record the release owner's decision in the release evidence record.

If no external resources are approved, stop at Stage 4 and keep the release status **blocked / early development**. Do not substitute local evidence for external gates.

## Owner inputs

No action is required from the owner to complete Stages 0–4 as repository/workstation work, except access to a workstation if commands must be run there. Before Stage 5, the owner must approve the proposed provider and budget. The owner must also provide or approve the production domain and name the operational/on-call owner.

## Current execution status

This document is a plan, not evidence that any stage has been executed. Track actual results, dates, commit SHAs, image digests, and artifact links in the release evidence record. Keep [production evidence issue #24](https://github.com/mojtaba-arvin/resilient-delivery/issues/24) open until every required target-environment gate is satisfied.
