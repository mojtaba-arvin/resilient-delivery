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

After the [workstation-runner image](https://github.com/mojtaba-arvin/resilient-delivery/pkgs/container/resilient-delivery-workstation) is published to the private GHCR package, run:

```bash
GH_TOKEN="$GH_TOKEN" bash scripts/workstation-readiness.sh
```

The host script authenticates to GHCR using the token's `read:packages` scope through a temporary Docker config (removed immediately after pull), then starts the prebuilt image. It mounts the current checkout at the same absolute path (needed for Compose bind mounts), passes the GitHub token only into the runner container, and does not install host packages. The package stays private; no irreversible public-visibility change is required. The runner executes Stage 0, Stage 1 and Stage 3, writes JSON receipts under `workstation-evidence/`, creates a **draft prerelease** named `workstation-evidence-<sha>-<timestamp>`, uploads a sanitized archive, and comments on Issue #31 with the link. It never creates or publishes a stable product release.

Use an immutable runner tag when reproducing a specific runner build:

```bash
WORKSTATION_RUNNER_IMAGE=ghcr.io/mojtaba-arvin/resilient-delivery-workstation:sha-<image-source-sha> \
  GH_TOKEN="$GH_TOKEN" bash scripts/workstation-readiness.sh
```

Use a GitHub token (prefer a classic PAT for GHCR) with `read:packages`, `contents:write`, and `issues:write`; set `GITHUB_USERNAME` only if it differs from the repository owner. The launcher sends the token to `docker login` via stdin and uses a temporary Docker config so it does not overwrite existing credentials. Do not place the PAT in command-line arguments, files, receipts, or shell tracing.

**Exit evidence:** `workstation-baseline.json`, `workstation-compose-smoke.json`, `workstation-benchmark.json`, runner image digest, source SHA, and the draft evidence release URL.

## Stage 1 — Local deployment rehearsal

Stage 1 is executed by `scripts/workstation-readiness.sh` inside the prebuilt runner image. It starts an isolated Compose project and verifies health/readiness, loopback-only publication, dashboard same-origin metrics proxy and authentication, authenticated ingestion, commit-before-202, idempotent replay, conflict rejection, graceful restart persistence, and SIGKILL abrupt-stop recovery. It removes only the disposable smoke project and its volume.

The runner does not install host packages. Its container has the Docker CLI/Compose and shares the host Docker socket. The runner is connected to the host network so it can test the loopback-published ports. See [Stage 0](#stage-0--establish-the-local-baseline) for the one-command invocation and token permissions.

**Exit evidence:** `workstation-compose-smoke.json` in the workstation evidence archive, tied to the exact source SHA and local collector image ID.

## Stage 2 — Local isolation and recovery rehearsal

1. Start two independent collector services, each with its own process, data volume, and test credential.
2. Prove credential A cannot access collector B and vice versa; verify stored observations remain separate.
3. Verify that configuring multiple tenant tokens in one collector fails closed.
4. Stop a collector cleanly, create a backup, verify its SHA-256, and restore into a fresh isolated volume with UID/GID `10001:10001`.
5. Verify readiness, expected records, idempotency replay, and conflicting-payload behavior after restore.
6. Keep the backup copy outside the source data directory. A second directory on the same workstation is only a rehearsal, not an independent backup destination.

**Exit evidence:** repeatable local isolation and restore results, with explicit limitations recorded.

## Stage 3 — Workstation performance baseline

The prebuilt runner starts a dedicated Compose collector with a disposable volume and test-only credential, then executes three benchmark trials (100 requests, concurrency 8, warm-up 20, 5-second pause). It records the candidate SHA, collector image ID, resource samples, authenticated queue/counter snapshots, status distribution, latency percentiles, committed events/sec, and DuckDB growth. It cleans up only its own benchmark Compose project and volume.

Review the generated `workstation-benchmark.json`:
1. Count only HTTP 202 as committed throughput; report 409/429/503 and transport errors separately.
2. Review p50/p95/p99, CPU, memory, queue pressure/rejections, and database growth.
3. Label results as workstation engineering measurements, not target capacity or a production SLO.

**Exit evidence:** `workstation-benchmark.json` in the uploaded draft evidence release, tied to the source SHA and immutable runner image reference.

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
