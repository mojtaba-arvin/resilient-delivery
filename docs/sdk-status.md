# SDK implementation and release status

This matrix separates code that exists from cross-SDK conformance evidence and package publication. An implemented SDK is not automatically conformance-verified or published.

| SDK | Implementation | Cross-SDK conformance | Publication |
|---|---|---|---|
| Web | Implemented | **Conformance-verified v1.0.0** (PR #177; exact-source [CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240)) | Not published as a standalone package |
| Node.js | Implemented | **Conformance-verified v1.0.0** (PR #177; exact-source [CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240)) | Private workspace package; not published to npm |
| Python | Implemented | **Conformance-verified v1.0.0** (PR #177; Python 3.11–3.13; exact-source [CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240)) | Not published to PyPI |
| Go | Implemented; PR #174 merged | **Conformance-verified v1.0.0** (PR #177; Go 1.26.x/1.27.x; exact-source [CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240)) | Go module not published |
| Android | Planned | Not applicable yet | Not published |
| iOS | Planned | Not applicable yet | Not published |

## State transition rules

- **Implemented:** SDK source and its SDK-specific unit tests are present in the repository.
- **Conformance-verified:** all applicable versioned shared cases pass for all implemented adapters, runtime-specific non-applicability is documented, the required real-collector E2E cases pass, and CI publishes an exact-source compatibility report.
- **Published:** a separate release decision authorizes registry publication, provenance, signing, versioning, and release automation. A passing conformance report does not authorize publication.

The compatibility report records the candidate PR head, checkout commit, source blob SHAs for each SDK, conformance-suite version, runtime versions, selected and skipped cases, and real-collector E2E status. Do not mark an SDK conformance-verified without that artifact.

## Verified v1 conformance evidence

- Shared contract: `configured-origin-delivery-v1`, suite `1.0.0`.
- Merged PR: [#177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177); main merge SHA `f0d8e4c5a6cef8c06b36028239e88d2498227c4d`.
- Exact candidate tested: `d8fad59ef08fd5fefac180c502a73d8ca6c68a23`.
- Exact-source [CI run and compatibility-report artifact](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240): Web and Node.js on Node 22; Python 3.11, 3.12, and 3.13; Go 1.26.x and 1.27.x. All four adapters passed.
- Rust collector validation, real-collector/Toxiproxy failover and idempotency integration, and the compatibility-report validator passed on the same candidate.
- Runtime exclusions are explicit: Node.js does not emit SDK-managed telemetry; Python has no request-scoped cancellation primitive and does not emit SDK-managed telemetry. The shared spec records the reasons.
- This evidence verifies the implemented SDK contract only. It does not publish an SDK package, authorize a stable SDK release, or establish owner-workstation or external production acceptance.

## Receipt conformance v1.1 — exact-source verification complete

- Additive suite: `spec/conformance/v1.1/cases.json`, suite version `1.1.0`; v1.0.0 fixtures and its exact-source report remain unchanged.
- PR [#264](https://github.com/mojtaba-arvin/resilient-delivery/pull/264) added the shared receipt vectors and Web, Node.js, Python, and Go adapters. PR [#274](https://github.com/mojtaba-arvin/resilient-delivery/pull/274) added optional W3C tracestate validation and the shared v1.1.0 vectors.
- Exact-source CI [#50327154764](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50327154764) passed the Web/Node adapters, Python 3.11/3.12/3.13, Go 1.26/1.27, protocol expansion, browser compatibility, Rust collector, container/Compose integration, and the `sdk-conformance` report job.
- The `sdk-compatibility-report` artifact (ID `17241381703`) records the exact candidate/checkout commits, source blob SHAs, runtime matrix, suite hash, and the `receipt.tracestate_immutable` vector selected by all four SDK adapters. This verifies the conformance harness, not production SDK receipt APIs.
- The separate workstation runner image PR validation [#50327154527](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50327154527) passed its local build smoke. GHCR package-write permission remains an independent release gate under [#265](https://github.com/mojtaba-arvin/resilient-delivery/issues/265).
- **Issue #247 remains open.** Remaining acceptance includes deterministic before/after-commit network/storage fault injection, timeout and queue-saturation coverage, process crash/restart recovery of in-flight receipt writes, idempotent worker replay after a crash, previous/current SDK schema compatibility, and production trace-context propagation through transport and worker boundaries.
- No SDK package publication is authorized by this conformance work.


## Receipt conformance v1.1 — W3C tracestate extension

- The shared receipt contract and schema include optional, ordered tracestate metadata tied to a valid traceparent.
- Web, Node.js, Python, and Go test adapters exercise the same valid multi-vendor/multi-tenant fixture and duplicate-key rejection.
- Coverage includes Trace Context Level 2 key/value grammar, empty members and values, duplicate keys, ASCII-only values, the 32-member limit, and the 512-character bound.
- The SDK conformance suite verifies adapter behavior; the collector's persisted receipt representation is addressed separately below.


## Collector operation-receipt tracestate persistence — merged PR #307

- PR [#307](https://github.com/mojtaba-arvin/resilient-delivery/pull/307) is merged into protected `main` at `fbad0d8a04c16879bd905a99cc3f475ce579a375`. Exact-head CI run [#50716765928](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50716765928) passed all required checks.
- The Rust `OperationReceipt` model accepts optional tracestate only when a valid, non-zero-ID traceparent is present. Validation follows Trace Context Level 2 grammar and the shared 32-member/512-character bounds.
- DuckDB schema v4 adds a nullable `tracestate` column through an additive v3-to-v4 migration. Older receipt JSON without the field remains readable as `tracestate: None`.
- The internal append/read path stores tracestate in both the receipt JSON and dedicated column. Tests cover tenant-scoped readback, persistence after database reopen, migration from v3, and immutability across receipt revisions.
- Duplicate receipt acknowledgements compare canonical JSON objects, so equivalent field ordering (including nested failure metadata) is treated as idempotent; this fix and its regression coverage are merged in PR #307.
- Current `main` includes the before/after-commit process-crash recovery test for receipt writes. **Issue #247 remains open.** PR [#310](https://github.com/mojtaba-arvin/resilient-delivery/pull/310) adds a candidate v1.2.0 shared HTTP retry-status matrix for all four SDKs; exact-head CI is pending. Queue/worker restart recovery, deterministic network/storage fault injection, timeout/queue-saturation, previous/current schema compatibility, and production worker/transport trace propagation remain open.


## Receipt and transport conformance v1.2.0 — exact-source evidence verified; collector recovery in progress

- PR [#323](https://github.com/mojtaba-arvin/resilient-delivery/pull/323) merged at `78dc9ac9bd7ae798899f93a848b1a85515e8206e`. Exact-head CI [#50786860603](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50786860603) passed all four SDK adapters, Rust collector, protocol expansion, browser compatibility, container/Compose integration, and the conformance report.
- Artifact [`sdk-compatibility-report` #17430914586](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50786860603) binds receipt suite v1.2.0, its schema and contract implementation, all four adapter blobs, and 46 selected receipt/validation/compatibility cases per SDK. Tested runtimes: Node.js 22, Python 3.11–3.13, and Go 1.26.x/1.27.x; the Web SDK test host is Node.js 22.
- The same run's [`network-fault-lab` artifact #17430634253](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50786860603) records passing latency, partition, peer-reset, 100% packet-loss, and collector idempotent-recovery scenarios. The collector storage-failure test and before/after-commit process-crash/replay tests are present on main; the Compose smoke also verifies SIGKILL recovery and idempotent replay.
- The v1.2 shared transport matrix uses the same retryable/terminal status vectors across Web, Node.js, Python, and Go. PR [#357](https://github.com/mojtaba-arvin/resilient-delivery/pull/357) extends the report generator to bind the transport-suite blob, all four transport test blobs, selected cases, and minimum runtime metadata; exact-head CI is pending.
- PR [#357](https://github.com/mojtaba-arvin/resilient-delivery/pull/357) also adds real collector operation-receipt API recovery after closing/reopening DuckDB, including tenant-scoped readback and replay idempotency; exact-head CI is pending.
- PR [#349](https://github.com/mojtaba-arvin/resilient-delivery/pull/349) carries the current trace-context propagation and observability/security integration work; exact-head CI is pending after a no-conflict mainline merge update.
- Declared runtime floors are Node.js `>=22`, Python `>=3.11`, and Go `1.26`. The Web SDK requires Fetch, AbortController, IndexedDB, and WebCrypto Ed25519; a numeric minimum browser version is not yet declared and is reported as `NOT_DECLARED`, not inferred from current-browser CI.
- **Issue #247 remains open.** Durable queue/worker restart recovery and idempotent worker replay depend on the durable retry/queue and worker work tracked by #252/#250. Do not equate SDK conformance, collector receipt persistence, or batch-ingestion recovery with durable operation-queue recovery. No package publication or production delivery guarantee is implied.
