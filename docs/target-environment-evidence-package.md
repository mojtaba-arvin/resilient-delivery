# Target-environment evidence package — Issue #24

**Repository:** `mojtaba-arvin/resilient-delivery`
**Evidence record date:** 2026-12-16
**Record status:** `BLOCKED — OWNER-HOST RECEIPTS AND GATEWAY PIN RECONCILIATION PENDING`
**Release status:** `EARLY DEVELOPMENT`
**Decision:** `NOT APPROVED`
**Decision owner:** Not recorded for a target deployment
**Approval timestamp:** Not applicable

This is the durable evidence index and execution protocol for one future target deployment. It deliberately records missing evidence as missing. It is not a production attestation, security certification, or authorization to provision infrastructure.

## 1. Candidate identity and provenance

| Field | Current record |
|---|---|
| Repository | `mojtaba-arvin/resilient-delivery` |
| Latest repository `main` inspected | `49c253829a57704c2bde59c49a41d4393977f75e` |
| Latest main URL | https://github.com/mojtaba-arvin/resilient-delivery/commit/49c253829a57704c2bde59c49a41d4393977f75e |
| Last full-product CI | NOT VERIFIED on current `main`. The latest workstation final-image run [#49688504829](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829) used source `96df56a96fb1f4a4aecb2e42e5da29b0aeeb8450` and failed Stage 0 at `pnpm test`; its artifact records the failure. The later CI run on current `main` was scope-gated to Go SDK validation, not the full product baseline. |
| Current-main follow-up CI | PASS — [CI run #49709602489](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49709602489) completed on exact `main` SHA `49c253829a57704c2bde59c49a41d4393977f75e`; its scope-selected Go SDK validation passed. This is not a full-product regression run. |
| Latest-main workflow validation | PASS — [workflow syntax run #49709602429](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49709602429) passed on exact current `main` SHA `49c253829a57704c2bde59c49a41d4393977f75e`. |
| CI completion | Current-main CI and workflow syntax checks passed, but the CI run was scope-gated to Go SDK validation. A full product baseline on current `main` remains unverified. Do not promote the partial run to full-product or target evidence, and do not close E-01–E-07. |
| Collector image digest | NOT RECORDED — no collector release candidate image has been published. |
| Workstation runner image digest and lock | FAILED — run [#49688504829](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829), source `96df56a96fb1f4a4aecb2e42e5da29b0aeeb8450`, published image digest `sha256:102908b62ae30ef7b9256515c84e5a758a42fb0a5acc64b326cad46b2229a86a` and passed provenance/SBOM verification, but final-image Stage 0 failed at `pnpm test` (exit code 1). Artifact [#16956647321](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829/artifacts/16956647321) records the failed Stage 0 receipt. Stages 0/1/3 did not complete; no image-lock/checksum release was created. |
| Target deployment identity | NOT SELECTED |
| Configuration revision | NOT RECORDED |
| Release tag / Stable release | NOT CREATED — no stable tag/release; candidate `v0.1.0-rc.1` is also absent pending Gateway pin/qualification reconciliation tracked in [Issue #164](https://github.com/mojtaba-arvin/resilient-delivery/issues/164). |

For a documentation-only pull request, the PR-specific workflow may intentionally skip product test suites and run the documentation validator plus required-check aggregation. A passing PR required-check result therefore validates only the applicable documentation-change gates; it must not be presented as a fresh full-product regression run or target-environment evidence.

The CI links prove repository automation for the recorded source SHA only. They do not prove a target image was built, deployed, scanned, or operated. Before a target run, select one exact source SHA, build the release image from it, record the registry/repository and immutable digest, and bind every subsequent result to that pair. Do not use a mutable tag as the evidence identity.

## 2. Evidence register

Allowed states: `PASS`, `FAIL`, `BLOCKED`, `NOT RUN`, `STALE`. A missing artifact is never a pass or N/A. Every PASS must link an immutable artifact and include the exact target, source SHA, image digest, configuration revision, operator, timestamp, procedure, observed result, and limitations.

| ID | Required claim | Current state | Required evidence before PASS |
|---|---|---|---|
| E-01 | Immutable image digest bound to exact source commit | BLOCKED | Registry image reference, `sha256` digest, build provenance, source SHA, build workflow and timestamp |
| E-02 | Real DNS, trusted TLS, renewal and external authenticated ingestion | BLOCKED | Public DNS resolution; externally collected certificate chain/SAN/expiry; successful renewal drill; ingress authorization; external client request and server-side commit receipt; health/readiness and authenticated metrics checks; redacted config |
| E-03 | One-process / one-volume / one-credential tenant isolation | BLOCKED | Target topology and host/service identities; separate volume IDs and credential IDs per tenant; bidirectional cross-credential denial; filesystem/host permission evidence; single-process multi-token fail-closed result; backup and admin-surface separation |
| E-04 | Independent encrypted backup and clean-volume restore | BLOCKED | Backup destination identity proving independence from source host/volume; encryption/key policy; stopped-writer backup record; SHA-256 sidecar; clean destination volume; restore as UID/GID `10001:10001`; readiness, row-count, receipt replay and conflict checks; measured RPO/RTO |
| E-05 | Repeated target-hardware performance trials | BLOCKED | Hardware/VM and OS/kernel details; immutable image digest; agreed expected/overload profiles and SLOs; at least three trials per profile; raw trial JSON; p50/p95/p99, committed events/sec, CPU, memory, queue pressure/rejections, DB growth and recovery observations |
| E-06 | Runtime security and operational ownership review | BLOCKED | Independent review of secret manager, rotation/revocation, image provenance and vulnerabilities, dependencies, host hardening, storage permissions, network exposure, log privacy, retention, alerting, incident response, named on-call owner and accepted residual-risk register |
| E-07 | Verified rollback with compatible prior image and backup | BLOCKED | Prior image digest and compatibility evidence for restored schema; verified backup ID/digest; isolated restore; controlled traffic drain; rollback operator; readiness and authenticated committed idempotent test batch; measured recovery point/duration; incident/drill record |

### E-02 — DNS, TLS and external ingestion protocol

1. Record the approved FQDN, DNS provider/zone owner, target IP and resolver observations from outside the target network.
2. Confirm only the trusted ingress is public. Verify the collector's direct host port is not publicly reachable and adapter, OTLP receiver and administrative ports are not exposed unintentionally.
3. Capture the certificate subject/SAN, issuer, full chain validation, validity interval, ingress configuration revision and external test timestamp. Redact private keys and secret values.
4. Exercise renewal using the actual ACME/CA path. Capture the renewal event and a fresh externally validated chain after renewal; a configured auto-renewal setting alone is not evidence.
5. From a client outside the host/network, send a minimized authenticated batch. Preserve request correlation/idempotency identifier, response status and independent server-side evidence that the batch committed before HTTP 202. Also verify unauthenticated ingestion and metrics are denied.
6. Record `/healthz`, `/readyz`, authenticated `/metrics`, DNS/TLS test commands, operator, UTC timestamps and artifact links.

### E-03 — Tenant isolation protocol

The supported production boundary is one collector process/service, one DuckDB volume, one bearer credential, one ingress authorization policy and one backup destination per tenant. Do not use shared-process token namespaces, per-token quotas, or idempotency namespaces as proof of tenant isolation.

For at least two separately provisioned tenant instances in the actual target:
- Record service/process identity, host or isolation boundary, volume ID/mount, credential-manager reference, ingress policy and backup destination for each.
- Prove tenant A's credential cannot read, write, inspect metrics, access backups or reach administrative surfaces for tenant B; repeat in the opposite direction.
- Prove host/storage permissions prevent cross-service volume access. Preserve sanitized command output and policy/config revision.
- Attempt multi-token configuration in a single collector and preserve the fail-closed startup result.
- Do not place bearer values, hashes usable as credentials, secret-manager exports or private configuration in this repository.

### E-04 — Independent backup and restore protocol

1. Stop the collector cleanly and verify no writer/WAL activity remains. Do not copy a live DuckDB database.
2. Back up using the documented `scripts/backup-restore.mjs` procedure. Record backup ID, source volume, destination provider/account/region, encryption method/key reference, object version, byte size and SHA-256.
3. Prove the destination is independent of the source host and source storage failure domain. A second directory, Docker volume, or disk on the same workstation/host is not independent.
4. Restore to a newly created isolated clean volume as UID/GID `10001:10001` (or explicitly correct ownership). Verify the sidecar before restore.
5. Start the candidate against the restored copy. Check readiness, expected row counts, a known idempotency receipt, replay behavior and conflicting-payload HTTP 409 without a duplicate observation.
6. Record elapsed backup/restore time, recovery point, data loss (if any), operator and evidence links.

### E-05 — Target-hardware performance protocol

Before measurement, the service owner must approve expected traffic, overload traffic, concurrency, request mix, trial duration, warm-up, rate-limit settings and numerical latency/throughput/error/recovery objectives. Do not infer SLOs from a workstation baseline.

Run at least three repeat trials at each agreed load profile on the actual target hardware, otherwise idle except for declared services. Bind each trial to the same image digest and configuration or explicitly version each variation. Preserve raw machine-readable output. Count only successfully committed HTTP 202 events as committed throughput; report 409, 429, 503 and transport failures separately. Capture p50/p95/p99, committed events/sec, CPU, memory, queue occupancy/availability/rejections, DuckDB growth and recovery after latency, partition and connection-reset faults.

### E-06 — Runtime security and ownership review

The review must identify reviewer and independence, date, exact target/config/image, findings, severity, disposition, evidence links and retest. Cover:
- Secret-manager injection, access scope, rotation, revocation and exposure checks.
- Image digest/provenance, image and OS package vulnerabilities, Rust/Node dependency advisories and documented exceptions.
- Host/kernel/container hardening, non-root UID/GID, read-only filesystem, dropped capabilities, no-new-privileges, network policy and exposed ports.
- Volume ownership/permissions, backup encryption/key custody, retention and restore access.
- Logs/metrics for absence of bearer tokens, request bodies, full URLs, IP addresses and stable device identifiers.
- Alert thresholds, dashboards, escalation, incident contacts, maintenance windows, service owner, on-call primary/backup and coverage acknowledgement.
- Residual risks with accountable acceptor and expiry/review date. No unowned or silently waived finding is accepted.

### E-07 — Rollback protocol

1. Select and record the previous known-good immutable image digest. Prove that binary supports the schema in the chosen verified backup; do not downgrade across an unsupported migration.
2. Stop or route away new ingestion. Preserve candidate data and logs; never overwrite the only copy.
3. Restore the selected backup to a separate clean volume and verify its checksum and ownership.
4. Deploy the prior image digest against the restored volume. Capture operator, exact commands, config revision and timestamps.
5. Verify health/readiness and send a small authenticated idempotent batch through the real ingress. Confirm it committed before accepting the response.
6. Re-enable traffic only after operator verification. Record recovery point, elapsed recovery time, data loss, deviations and follow-up actions.

## 3. Known evidence versus target evidence

The following repository evidence is useful regression coverage, but cannot be promoted to target-environment PASS:

- [Candidate product-source baseline `2df58fcfb98e1e396605f977536efa227e567b92`](https://github.com/mojtaba-arvin/resilient-delivery/commit/2df58fcfb98e1e396605f977536efa227e567b92) remains the last baseline containing the Issue #31 workstation baseline runner, trusted policy workflow regression suite, CI-triggered Compose rehearsal, and PR #66's SIGKILL abrupt-stop recovery regression. Its exact-main CI #46698228901 and workflow syntax #46698228905 passed. Repository `main` has since advanced through documentation/operations maintenance PRs #74, #76 and #77 to `a6531113fc35f7c1c7da8a9d2843f1a12370c79a`; the latest exact-main CI #46833711738 and workflow syntax #46833711704 both passed. These hosted checks remain regression evidence only and do not satisfy workstation or target-environment execution.
- [Issue #24 history](https://github.com/mojtaba-arvin/resilient-delivery/issues/24) records CI container isolation and TLS/restore smoke results as regression-only.
- [Issue #31](https://github.com/mojtaba-arvin/resilient-delivery/issues/31) is the separate zero-infrastructure workstation rehearsal tracker. Its checklist remains distinct from this target evidence register.
- [Zero-infrastructure release path](zero-infrastructure-release-path.md) defines local rehearsals and the owner-approval boundary.
- [Backup, restore and TLS procedure](backup-restore-tls.md) defines the operational method; it does not demonstrate that an external destination or real domain exists.
- [Security threat model](security-threat-model.md) records current controls and remaining runtime validation.

### Current repository and runner state — 2026-12-13

- PR [#152](https://github.com/mojtaba-arvin/resilient-delivery/pull/152) remains valid hosted regression evidence: exact-head CI [#48945647619](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/48945647619) passed the container backup/restore integration, including SHA-256 verification, restore ownership/readiness, idempotency replay (202), and conflicting replay (409).
- PR [#177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177) exact candidate `d8fad59ef08fd5fefac180c502a73d8ca6c68a23` passed [CI run #49136386240](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240), including the Compose boundary, real-collector backup/restore, tenant isolation, TLS/OTLP profiles, and SDK failover integration. This is hosted regression evidence only.
- PR [#181](https://github.com/mojtaba-arvin/resilient-delivery/pull/181) merged as `678320dfd216a5dc2ca09390153740df424b42db`, making the workstation runner's push/dispatch run name correlate with the Gateway request ID. PR [#182](https://github.com/mojtaba-arvin/resilient-delivery/pull/182) merged as `494928aa3b1937a8653d65cb3b7e8087132b01b3`, making the Parquet unwritable-destination test root-safe and fixing the workflow validator's checkout guard for unrelated PRs.
- Exact-current-main CI [#49147624906](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49147624906) passed the selected full baseline on `494928aa3b1937a8653d65cb3b7e8087132b01b3`; workflow syntax [#49147624924](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49147624924) also passed. The baseline includes pnpm checks, Node integration/regression tests, Rust format/clippy/tests/release build, Compose profile validation, and Docker image build. These remain repository regression evidence only.
- The previous workstation image attempt [#48970487733](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/48970487733) produced the partial immutable image digest `sha256:d2c4a398be9a36785c5c6453578c6489c1716dd4af99c2c453046fcd7c37eecf` for source `83927950dc6c684b4817cd4f2e64bb9e2fbe7541`; its signed provenance and SBOM verification passed. Its final-image Stage 0/1/3 runtime did not complete: the root process bypassed the test's read-only directory mode, and the run was cancelled before a checksummed lock/draft release was created. Do not treat that digest as an accepted runner lock.
- Pre-fix main image run [#49136919123](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136919123), source `f0d8e4c5a6cef8c06b36028239e88d2498227c4d`, was still in progress at this record update. Current-main image run [#49147624934](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49147624934), source `494928aa3b1937a8653d65cb3b7e8087132b01b3`, is queued behind it and includes the root-safe test fix. No current-main runner digest/lock is available until that run reaches a terminal result and its lock/checksum release is read back.
- Owner-workstation Stages 0, 1 and 3 receipts remain outstanding. A GitHub-hosted final-image runtime result, even if successful, is not owner-hardware evidence. The bounded GitHub-hosted no-checkout preflight remains separate and does not collect owner receipts.
- Issue #100's immutable collector candidate publication workflow is implemented on `main` through PR #109. Operational acceptance still requires an explicitly authorized version-tag run and read-back of the collector image digest/provenance draft-release assets; no collector version tag or release was created.
- The candidate tag `v0.1.0-rc.1` remains absent because the target's pinned Gateway source/skill does not match the executing untagged Gateway RC; no tag mutation occurred (Issue #164). The stale `docs/remaining-release-gates` branch has no unique content, but its deletion remains blocked by the same Gateway pin/contract qualification mismatch; no direct GitHub deletion bypass was used.
- Optional external production work in #97 remains unstarted by design. No provider, domain, spend, external deployment, target deployment artifact, owner-workstation baseline, target-hardware trial, independent backup object, runtime review or rollback drill is available to attach. Do not infer completion from scripts, merged PRs, CI or runbooks.

## 4. Exact external owner actions required

The latest explicit owner decision recorded in Issue #24 (2026-11-26) states that there is no VPS, cloud account, domain or independent backup destination, and forbids new spend without explicit approval. Reconfirm this state before scheduling external work. No infrastructure was provisioned by this change.

| Owner action | Required decision/input | Why it blocks |
|---|---|---|
| A-01 — Approve target infrastructure and budget | Choose provider, account, region and host/resource sizes; approve an explicit one-time/monthly budget, renewal terms and teardown plan | No target host exists to deploy or benchmark |
| A-02 — Supply/approve production domain | FQDN, DNS-zone control/owner and authority to configure records and ACME renewal | No real DNS name or certificate renewal path can be tested |
| A-03 — Establish credential administration | Approved secret manager, credential administrator, rotation/revocation policy and secure handoff channel | No target bearer credential or key custody evidence |
| A-04 — Provide independent backup destination | Separate failure domain/account/provider, encryption/key ownership, retention and restore permissions | Same-host/local copies do not meet independent-backup requirement |
| A-05 — Identify target hardware and access | Hardware/VM SKU, CPU/RAM/storage/IOPS, OS/kernel, network shape and authorized benchmark window | Workstation numbers cannot establish target capacity |
| A-06 — Name operational ownership | Accountable service/release owner, on-call primary and backup, escalation contacts, coverage hours and alert response acknowledgement | No operator can own incidents or authorize rollback |
| A-07 — Authorize independent security review | Reviewer/organization, scope, access window and residual-risk acceptance authority | Runtime security and operational review are not complete |

After A-01 through A-07 are supplied, prepare a minimal external pilot proposal with exact costs and teardown before provisioning. Execute E-01 through E-07 against one frozen candidate. The release owner must review every artifact and record a dated `approved` decision. Owner inputs do not themselves count as evidence; each drill must be executed and its result attached.

## 5. Release decision and guardrails

**Current decision: BLOCKED / EARLY DEVELOPMENT.**

- No stable tags, Stable GitHub releases, production-readiness claims or multi-tenant claims.
- Do not claim shared-process multi-tenancy. Preserve one process, one volume and one credential per tenant.
- Do not claim native OTLP protobuf/gRPC support in the Rust collector; the optional external OpenTelemetry Collector gateway provides that integration.
- Do not convert local Compose, CI, workstation benchmarks or same-host backup copies into target-environment evidence.
- Do not create paid infrastructure, register a domain, enable subscriptions or incur usage charges without explicit owner approval.
- Keep Issue #24 open until E-01 through E-07 are independently evidenced and the release owner records approval.

## 6. Per-run evidence receipt template

Copy once per executed drill; do not overwrite earlier receipts.

```yaml
evidence_id: "E-xx"
status: "NOT RUN"
requirement: ""
target_id: ""
source_commit: ""
image: ""
image_digest: ""
configuration_revision: ""
operator: ""
reviewer: ""
started_at_utc: ""
completed_at_utc: ""
procedure_and_commands: []
expected_result: ""
observed_result: ""
artifact_uris: []
artifact_sha256: []
limitations: []
findings: []
owner_approval: ""
```

All artifacts must be retrievable by reviewers. For artifacts stored outside Git, record immutable object/version identifiers, SHA-256, byte size, access owner and retrieval instructions. Redact secrets and personal host paths. A statement that a test ran, a local filesystem path, or a checksum without retrievable bytes is insufficient.


## Current repository and runner state — 2026-12-16 (verified)

- Protected `main` is `49c253829a57704c2bde59c49a41d4393977f75e`.
- CI run [#49709602489](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49709602489) and workflow syntax run [#49709602429](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49709602429) completed successfully on that exact SHA. The CI run's scope-selected Go SDK validation passed; it did not execute the full product baseline. Do not claim a current-main full-product CI pass from these runs.
- Workstation runner run [#49688504829](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829) used source `96df56a96fb1f4a4aecb2e42e5da29b0aeeb8450`. It published digest `ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:102908b62ae30ef7b9256515c84e5a758a42fb0a5acc64b326cad46b2229a86a`; signed provenance and OCI SBOM/provenance descriptor verification passed. The exact-digest runtime then failed in Stage 0 because `pnpm test` returned exit code 1. Typecheck, build, Rust audit/format/Clippy/tests/release build, and the prebuilt collector image build completed successfully in that receipt. The failure receipt is retained as artifact [#16956647321](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829/artifacts/16956647321). This image is not an accepted lock and no lock/checksum release was published.
- The failed Stage 0 receipt does not prove a runner-timeout problem: it records a test command failure, not a duration-limit cancellation. Diagnose and repair the failing `pnpm test` command before changing timeouts or claiming a performance improvement.
- Owner Linux workstation Stages 0, 1, and 3 receipts remain outstanding. GitHub-hosted final-image execution is not owner-workstation acceptance.
- No collector version tag, candidate collector image, stable release, external deployment, target-hardware benchmark, independent off-host backup, runtime security review, or rollback drill is established by these CI runs.


## Runtime budget and cache evidence — 2026-12-16

- Exact final-image run [#49688504829](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49688504829) took 109m 43s against the current 360-minute publish-job timeout; the historical 120-minute limit applied to the earlier pre-optimization attempt. The multi-architecture image build ran about 69m 16s; its BuildKit GHA cache import had zero layer hits, and it exported the `workstation-runner` cache in about 110 seconds.
- Stage 0 baseline then ran about 37 minutes and failed at `pnpm test` because the runner image omitted workflow fixtures. Stage 1 and Stage 3 were not reached. The full 0/1/3 path is therefore not yet proven to fit the timeout.
- The main workflow imports/exports `type=gha,scope=workstation-runner`. The zero cache hits on run #496885 were caused by run-specific `BUILD_RUN_ID`, `BUILD_RUN_ATTEMPT`, and `BUILD_RUN_URL` ARG declarations before the expensive toolchain/dependency layers. PR #232 moves those ARG declarations immediately before the final metadata LABEL, after the expensive layers. Its PR-only cache uses a separate `workstation-runner-pr` scope and is not assumed to be readable from protected main. The first post-merge main run will populate the protected-main cache; subsequent main runs must demonstrate real cache hits. The current publish timeout is 360 minutes and remains unchanged.
- Keep the current 360-minute publish timeout and all acceptance stages; no timeout increase or stage removal is proposed. If the next run still approaches the limit, optimize the actual cache/build path or split publication and runtime validation into correlated jobs while preserving exact digest, source, provenance, and evidence binding.


## Latest execution checkpoint — 2026-12-16 (post-PR #232)

- Protected `main` is `fd18cabe4e162e53fbc673dc38ca1aea9f1ef991`, produced by the successful squash merge of PR [#232](https://github.com/mojtaba-arvin/resilient-delivery/pull/232).
- The merged change re-includes only the four workflow fixtures needed by the workstation baseline tests, runs `pnpm test` inside the exact PR-built workstation image, and moves run-specific Docker build arguments after expensive dependency layers. PR validation used a separate `workstation-runner-pr` BuildKit cache scope; it does not claim that cache was seeded into the protected-main scope.
- Exact-main workflow syntax [#49727532142](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727532142) and workstation launcher validation [#49727532165](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727532165) passed on this SHA.
- Exact-main CI [#49727532107](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727532107) and workstation image/final-image workflow [#49727531931](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727531931) were in progress when this checkpoint was written. No full-product CI, hosted Stages 0/1/3, final-image runtime pass, evidence artifact, image lock, or checksum is claimed until exact run completion and artifact read-back.
- Owner Linux workstation Stages 0, 1, and 3 remain outstanding. A GitHub-hosted result cannot satisfy owner-host acceptance. The Linux requirement is unchanged; macOS/Docker Desktop is not an accepted reference host.
- No collector version tag, candidate collector image, Stable release, external deployment, or SDK package publication is authorized or claimed.
