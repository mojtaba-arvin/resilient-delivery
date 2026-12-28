# Target-environment evidence package — Issue #24

**Repository:** `mojtaba-arvin/resilient-delivery`
**Evidence record date:** 2026-12-28
**Record status:** `BLOCKED — EXTERNAL TARGET EVIDENCE E-01–E-07 NOT RECORDED`
**Release status:** `EARLY DEVELOPMENT`
**Decision:** `NOT APPROVED`
**Decision owner:** Not recorded for a target deployment
**Approval timestamp:** Not applicable

This is the durable evidence index and execution protocol for one future target deployment. It deliberately records missing evidence as missing. It is not a production attestation, security certification, or authorization to provision infrastructure.

## Current acceptance decision — 2026-12-28

The maintainer decision recorded in [Issue #24](https://github.com/mojtaba-arvin/resilient-delivery/issues/24) on 2026-12-25 supersedes earlier owner-workstation acceptance requirements in this historical evidence record:

- Protected-main exact-SHA final-image CI, with verified immutable image digest, signed provenance, SBOM/provenance descriptors, and read-back evidence manifest/checksums, is sufficient repository acceptance evidence for Stages 0, 1, and 3.
- Exact-head container integration CI is the required repository evidence for Stage 2 tenant isolation and backup/restore.
- Additional owner Linux workstation Stages 0/1/3 receipts are optional and are not a prerequisite for closing the repository acceptance gates.
- The optional external-host runner and its receipts do not establish the separate external-production target gates E-01–E-07. Those remain blocked until an actual target, independent backup, security/ownership review, and rollback evidence are selected and verified.

Earlier entries below that say owner-workstation receipts are required, that hosted CI cannot satisfy Stages 0/1/3, or that the old 2026-12-13 record status is current are historical snapshots superseded by this decision. Do not treat them as current acceptance criteria.


## 1. Candidate identity and provenance

| Field | Current record |
|---|---|
| Repository | `mojtaba-arvin/resilient-delivery` |
| Latest repository `main` inspected | `3e3fe95327afe262381e4795280cc69c08d2bcc4` |
| Latest main URL | https://github.com/mojtaba-arvin/resilient-delivery/commit/3e3fe95327afe262381e4795280cc69c08d2bcc4 |
| Last full-product CI | NOT VERIFIED on current `main`. The previous full selected baseline [#49147624906](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49147624906) is tied to `494928aa...`, not current main. Exact-current-main CI [#49736896788](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49736896788) passed its documentation-only validation and required-check aggregation; product-specific suites were scope-skipped. |
| Current-main follow-up CI | PASS — [CI run #49736896788](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49736896788) passed on exact `main` SHA `3e3fe95327afe262381e4795280cc69c08d2bcc4`; its documentation-only validation and required-check aggregation passed. This does not constitute a full-product regression run. |
| Latest-main workflow validation | PASS — [workflow syntax run #49736896775](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49736896775) passed on exact current `main` SHA `3e3fe95327afe262381e4795280cc69c08d2bcc4`. |
| CI completion | Exact-main CI and workflow syntax checks passed on `3e3fe953...`; product-specific suites were scope-skipped because the merge was documentation-only. This remains repository/policy evidence only, not a full-product regression or target deployment receipt, and does not close E-01–E-07. |
| Collector image digest | NOT RECORDED — no collector release candidate image has been published. |
| Workstation runner image digest and lock | IN PROGRESS — [run #49727531931](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727531931) is validating the final image against older source `fd18cabe4e162e53fbc673dc38ca1aea9f1ef991`; image publication, signed provenance, provenance verification, and OCI SBOM/provenance descriptors passed, while exact-digest Stages 0/1/3 remain in progress. Current-main run [#49737901137](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49737901137) is correlated to `3e3fe95327afe262381e4795280cc69c08d2bcc4` and initially pending behind the older serialized workflow. No terminal runtime evidence, immutable lock/checksum, or draft lock release is claimed. |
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
| A-08 — Set workstation GHCR package visibility | For the already-authorized personal-account package `resilient-delivery-workstation`, use Package settings → Danger Zone → Change visibility → Public, then confirm the package name | GitHub exposes no supported REST/GraphQL visibility mutation for this personal-account package; the documented UI operation is irreversible. No PAT or repository-visibility change is permitted for this task |

A-08 is already authorized by Issue #265; it is a separate package-settings UI action and does not authorize a repository visibility change or any PAT use. After A-01 through A-07 are supplied, prepare a minimal external pilot proposal with exact costs and teardown before provisioning. Execute E-01 through E-07 against one frozen candidate. The release owner must review every artifact and record a dated `approved` decision. Owner inputs do not themselves count as evidence; each drill must be executed and its result attached.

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


## Verified execution checkpoint — 2026-12-16 (supersedes earlier repository-state snapshots)

- Protected `main` at the time of this record is `9c7e9e91da0f7c2f5274b6acefcf289801127cfb`. Exact-main CI [#49734675469](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49734675469) and workflow syntax [#49734675378](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49734675378) passed on this SHA.
- PR [#232](https://github.com/mojtaba-arvin/resilient-delivery/pull/232) merged at `fd18cabe4e162e53fbc673dc38ca1aea9f1ef991`. Its fix adds only the four workflow fixtures needed by workstation baseline tests, runs `pnpm test` in the exact PR-built image, and separates PR BuildKit cache scope from protected-main cache.
- Workstation runner image/final-image workflow [#49727531931](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727531931) is tied to `fd18...`, not the later `9c7e...` main SHA, and remains in progress at the time of this record. No Stage 0/1/3 completion, final evidence artifact, immutable lock, or checksum is claimed from an in-progress run. Rebuild and validate against current protected main after the workflow definition changes are incorporated.
- CI on `9c7e...` is a passing repository CI run; it does not prove that the owner Linux workstation completed Stages 0, 1, and 3. Owner-host receipts remain outstanding. Keep Issues #24 and #31 open until the exact image digest and receipts are attached and independently reviewed.
- Collector candidate publication (#100) remains separate from workstation evidence. No collector version tag, candidate collector image, Stable release, external deployment, target-hardware benchmark, independent off-host backup, runtime security review, or rollback drill is established by the runs above.
- The earlier `49c253...` and `fd18...` snapshots in this document are historical checkpoints, not the current protected-main SHA. Never substitute their run results for evidence bound to a newer SHA.
- Gateway GH-020 request [#7041](https://github.com/mojtaba-arvin/github-agent-gateway/issues/7041) completed successfully and updated PR #231 to current main with `behind_by: 0`. The queue initially failed to discover a durably admitted request; the reproducible queue-drain defect is recorded in Gateway Issue [#7034](https://github.com/mojtaba-arvin/github-agent-gateway/issues/7034). PR #231 was closed as superseded because its documentation snapshot remained stale; current-main replacement PR [#234](https://github.com/mojtaba-arvin/resilient-delivery/pull/234) carries the corrected record. No merge of either documentation PR is claimed here.


## Current protected-main follow-up — 2026-12-16

- PR [#234](https://github.com/mojtaba-arvin/resilient-delivery/pull/234) merged this evidence refresh at exact protected-main SHA `3e3fe95327afe262381e4795280cc69c08d2bcc4`. Exact-main CI [#49736896788](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49736896788) and workflow syntax [#49736896775](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49736896775) passed; product-specific tests were scope-skipped because the merge was documentation-only.
- Gateway GH-005 [#7054](https://github.com/mojtaba-arvin/github-agent-gateway/issues/7054) and [#7055](https://github.com/mojtaba-arvin/github-agent-gateway/issues/7055) deleted the two superseded evidence refs after validating exact branch/default SHAs, open-PR/Issue/workflow guards, and ref absence. Final branch inventory: protected `main` only.
- Hosted final-image run [#49727531931](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49727531931) remains on older source `fd18...`; image publication and provenance/SBOM verification passed, while Stages 0/1/3 are in progress. Current-main run [#49737901137](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49737901137) was dispatched through GH-001 [#7070](https://github.com/mojtaba-arvin/github-agent-gateway/issues/7070) on exact `3e3fe953...` and initially observed pending behind the earlier workflow.
- Neither hosted run is owner-workstation acceptance. Owner Linux Stages 0/1/3 receipts remain outstanding. No collector candidate tag, Stable release, package publication, paid infrastructure, or external deployment is authorized by this record.
