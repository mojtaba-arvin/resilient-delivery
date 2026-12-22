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
- **Issue #247 remains open.** Remaining acceptance includes deterministic network/storage fault injection before and after durable commits (beyond the existing receipt-write crash test), timeout and queue-saturation coverage, queue/worker restart recovery with idempotent replay after a crash, and previous/current SDK schema compatibility. PR #345 adds production trace-context propagation through ingestion, transport retries, and worker persistence; do not mark #247 complete until the remaining failure/recovery matrix and exact-head CI pass.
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
- Current `main` includes the before/after-commit process-crash recovery test for receipt writes. PR #345 adds production trace-context propagation through transport and worker boundaries; exact-head CI is pending. **Issue #247 remains open** for queue/worker restart recovery, idempotent replay after crash, deterministic network/storage fault injection beyond the existing receipt-write test, timeout/queue-saturation, and previous/current SDK schema compatibility.


## Receipt conformance v1.2.0 — implementation in progress

- Additive suite: `spec/conformance/v1.2/receipt.json`; it extends v1.1.0 without changing the receipt schema version.
- The shared suite adds transition, validation, and compatibility vectors for terminal states, normalized failure reasons, retry/attempt monotonicity, immutable identity and trace context, timestamp/expiry ordering, duplicate/stale/conflicting acknowledgements, and legacy/current schema-v1 receipts.
- Web and Node consume the shared validation/compatibility vectors through the canonical contract validator. Python and Go now validate the same field, timestamp, failure, trace-context, and transition rules in their adapters. The Rust collector also consumes the shared validation/compatibility vectors and enforces the same expiry ordering.
- The shared v1.2 receipt contract and receipt conformance vectors are on `main` through PR #323. This branch adds the separate v1.2 HTTP transport matrix. The exact-source compatibility report for the full current suite remains pending on PR #345; do not mark v1.2.0 verified until the generated report and all runtime jobs pass.
- This suite is contract compatibility evidence, not proof of durable collector receipt persistence or restart recovery. Those gates remain tracked separately under #247.
