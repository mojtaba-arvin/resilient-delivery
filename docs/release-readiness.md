# Release readiness — local/self-hosted first

Resilient Delivery is an open-source project. Its primary release target is a **zero-cost, local/self-hosted Docker Compose deployment**. A public domain, cloud account, paid host, or external DNS is not required to install or use it locally.

Keep two release claims separate:

- **Local/self-hosted ready:** a developer can build, run, operate, back up, restore, and upgrade the stack on their own machine/server using the documented Compose path.
- **Externally exposed production ready:** a specific operator deployment has real DNS/TLS, independent backup storage, target-capacity measurements, runtime security review, operational ownership, and a tested rollback.

Passing the local track never implies the external production track passed. Do not describe the collector as shared-process multi-tenant; the supported isolation boundary remains one process, one volume, and one credential per tenant.

## Release decision

The release owner records a scoped decision: **blocked**, **candidate**, or **approved**.

- **Blocked:** a required gate for the selected release track is missing, failed, stale, or lacks retrievable evidence.
- **Candidate:** source and CI gates pass on the exact candidate commit; the remaining scoped acceptance evidence is being collected.
- **Approved:** every required gate for the stated scope is complete, reviewed, and attached to the release record.

The current repository remains early development until the local/self-hosted track has real acceptance evidence. A merged PR or green subset of CI is not approval.

## Required local/self-hosted gates

### 1. Source and CI integrity

- [ ] Record the full candidate source SHA; build/test against that exact checkout.
- [ ] All required GitHub Actions checks for that SHA completed successfully; no skipped required job, cancelled/stale run, or missing artifact is treated as pass.
- [ ] Web SDK typecheck, tests, production build, and supported-browser checks pass.
- [ ] Node SDK and protocol integration tests pass.
- [ ] Rust formatting, Clippy with warnings denied, serialized tests, and release build pass.
- [ ] Dependency/security audit passes without suppressing yanked-package warnings or broadening advisory exceptions.
- [ ] Container/Compose, tenant-isolation, backup/restore, abrupt-stop recovery, and network-resilience regression jobs pass.
- [ ] Review exact job logs and artifacts; retain run links and the image ID/digest associated with the candidate SHA. For a version-tag candidate, verify the SBOM and signed GitHub artifact attestation against the exact OCI digest, tag source SHA/ref, and release workflow identity; retain the attestation URL in the release manifest.

### 2. Reproducible workstation baseline

- [ ] Run the no-checkout workstation launcher from a Linux host with Bash, curl, Docker Engine, and an exported classic `GH_TOKEN` (`public_repo` or `repo`, plus `read:packages`): `bash -o pipefail -c 'curl -fsSL https://raw.githubusercontent.com/mojtaba-arvin/resilient-delivery/main/scripts/workstation-readiness.sh | bash'`.
- [ ] The runner image carries the exact source SHA and preinstalled Node/pnpm, Rust/Cargo, audit, Docker CLI/Compose, and locked dependency caches; the host installs no language toolchains and does not clone or mount the repository.
- [ ] Review `workstation-baseline.json`; it records OS/architecture, tool versions, source SHA, command exit codes/durations, and local collector image ID. The runner also produces the Compose-smoke and three-trial benchmark receipts.
- [ ] Keep the local image identifier distinct from a registry digest; do not claim an immutable published image from a local image ID. GitHub-hosted preflight receipts are not owner-workstation evidence.

**GHCR package visibility gate — Issue #265:** The `resilient-delivery-workstation` image is scoped to the personal account. GitHub documents no REST or GraphQL mutation for changing a personal-account package's visibility; the supported operation is the package settings UI (**Package settings → Danger Zone → Change visibility → Public**). GitHub warns that Public cannot be reversed to Private. The owner authorization is recorded in #265. No PAT was used, repository visibility was not changed, and the package must not be called public until an anonymous `docker pull` succeeds and the digest is recorded.

### 3. Local Docker Compose operation and recovery

- [ ] From a clean checkout, build and start the documented Compose service without a cloud account or paid dependency.
- [ ] Confirm health/readiness, loopback-only host binding, authenticated ingestion and metrics, commit-before-202, replay (202), conflict (409), and persistent volume behavior.
- [ ] Confirm the loopback-only dashboard page and same-origin authenticated `/metrics` proxy work without permissive CORS.
- [ ] Review the `workstation-compose-smoke.json` receipt produced by the no-checkout runner; it verifies graceful restart and SIGKILL abrupt-stop recovery against the same disposable container and volume.
- [ ] Verify graceful restart and SIGKILL abrupt-stop recovery against the same disposable container and volume.
- [ ] Verify secrets are generated locally, not committed, printed, or included in receipts.

### 4. Tenant isolation and local backup/restore

The supported tenant boundary is one collector process, one bearer credential, and one DuckDB volume per tenant. Shared-process multi-tenant storage is not supported.

- [ ] Review passing container CI evidence for two independent processes, distinct volumes and credentials, bidirectional cross-credential rejection, separate committed observations, and fail-closed multi-token startup.
- [ ] On the workstation, repeat isolation when practical using disposable data and distinct test-only credentials; retain sanitized evidence.
- [ ] Stop the collector cleanly before taking a DuckDB backup; never copy a live database.
- [ ] Verify the backup SHA-256 sidecar and restore into a fresh disposable volume/path as UID/GID `10001:10001`.
- [ ] Verify readiness, expected observations, idempotency replay (202), and conflicting payload (409) after restore.
- [ ] Record that a second local directory/volume is only a restore rehearsal, not an independent disaster-recovery backup.

### 5. Workstation performance baseline

- [ ] Run at least three benchmark trials against a dedicated test collector.
- [ ] Retain raw JSON and record hardware, OS/kernel, source SHA, image identifier, rate-limit settings, request count, concurrency, warm-up, duration, and database growth.
- [ ] Interpret only HTTP 202 as committed throughput; report 409/429/503 and transport errors separately.
- [ ] Capture p50/p95/p99, committed events/sec, CPU, memory, queue pressure/rejections, and database growth.
- [ ] Label the results as workstation engineering measurements, not universal capacity or an SLO.

### 6. Local security and operator documentation

- [ ] Confirm non-root execution, read-only filesystem where supported, dropped capabilities, no-new-privileges, bounded request/body/queue limits, loopback-only default host binding, and one-token startup.
- [ ] Confirm logs/metrics do not disclose credentials, request bodies, full URLs, IP addresses, or stable device identifiers.
- [ ] Document token generation/rotation, retention, backup/restore, upgrade compatibility, resource limits, troubleshooting, cleanup/uninstall, and rollback.
- [ ] Document optional TLS/reverse-proxy setup for LAN or internet exposure and clearly state that the default loopback HTTP endpoint is not internet-ready.
- [ ] Review the threat model and record unresolved risks and their owners.
- [ ] If the selected deployment uses Vault Transit, validate the real Vault policy, TLS trust, token lifecycle, key backup/recovery, and Ed25519 key-name rotation/revocation on the target environment. In-process mock tests are adapter contract evidence only and do not satisfy live KMS/HSM acceptance.

### 7. Local rollback rehearsal

- [ ] Retain a previous compatible local image and a verified backup.
- [ ] Restore into a separate disposable volume; do not overwrite the only database copy.
- [ ] Verify the previous image supports the restored database schema before rollback.
- [ ] Start the previous image against the restore, verify readiness, and send a small authenticated idempotent test batch.
- [ ] Record the operator, image IDs, backup checksum, elapsed recovery time, and deviations.

## Optional external production profile

These checks apply only when an operator chooses to expose a deployment outside the local host. They are **not prerequisites for local/self-hosted use**.

- [ ] Pin the deployed image by immutable registry digest and record the exact source SHA.
- [ ] Verify real DNS, public TLS certificate chain/SAN/renewal, trusted ingress, and authenticated ingestion from outside the host.
- [ ] Use an encrypted backup destination in an independent failure domain; verify checksum and clean-volume restore as UID/GID `10001:10001`.
- [ ] Run repeated expected-load and overload trials on the actual target hardware against agreed SLO/RTO/RPO.
- [ ] Complete runtime security review, secret-manager delivery/rotation, host hardening, storage permissions, on-call ownership, and residual-risk acceptance.
- [ ] Exercise rollback using the previous compatible image and verified backup.
- [ ] Record provider, region, resource sizes, budget, FQDN/DNS owner, backup failure domain, operational owner, and decision timestamp.

No cloud resource, paid service, domain, or external pilot may be provisioned without explicit owner approval.

## Evidence record

Fill every field for the selected release scope. Use `not run` or `not applicable` explicitly.

| Field | Evidence |
|---|---|
| Release scope: local/self-hosted or external production | |
| Candidate version | |
| Full source commit SHA | |
| Exact CI run URL and completion time | |
| Required jobs and artifact links | |
| Collector image digest | |
| Workstation runner image digest and source commit | |
| Workstation baseline JSON | |
| Local Compose smoke JSON | |
| Tenant-isolation evidence and CI links | |
| Backup/restore checksum and receipt | |
| Parquet snapshot regeneration and row-count verification | |
| Benchmark JSON (three or more trials) | |
| Local image ID / external immutable digest | |
| Security/runbook review | |
| Rollback image, backup, operator and result | |
| Decision: blocked / candidate / approved | |
| Decision owner and timestamp | |

## Target-environment evidence package

The per-deployment evidence register, target execution protocols, current blocked status, and exact external owner actions are maintained in [Target-environment evidence package](target-environment-evidence-package.md). Update that package with immutable artifact links and per-run receipts; do not treat local CI or workstation rehearsals as target-environment PASS.

## Current project boundary

Until the local/self-hosted evidence record is approved, describe the repository as early development. A local/self-hosted approval does not authorize or certify an internet-facing production deployment. OTLP protobuf/gRPC is provided by the optional external OpenTelemetry Collector gateway, not natively by the Rust collector.