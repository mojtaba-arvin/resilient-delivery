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

## Receipt conformance v1.1 — implementation merged; verification incomplete

- Additive suite: `spec/conformance/v1.1/cases.json`, suite version `1.1.0`; v1.0.0 fixtures and its exact-source report remain unchanged.
- Merged PR [#264](https://github.com/mojtaba-arvin/resilient-delivery/pull/264) at merge SHA `cb8e51430673a1103c0fe23eb5c38d36973c89d9` adds shared receipt vectors and Web, Node.js, Python, and Go adapters. Coverage includes first attempt, retry counters, accepted-to-delivered, expiry, duplicate acknowledgement, stale revision, same-revision conflict, monotonic update timestamps, W3C traceparent validation, and payload-field exclusion.
- Exact-main CI [#50278126531](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50278126531) and workflow syntax [#50278126377](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50278126377) passed on the merge SHA. The workstation runner publication [#50278126324](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50278126324) failed at the separate GHCR package-write boundary; it is not an SDK conformance failure.
- **Do not mark v1.1 conformance verified yet.** The current merged change does not establish a retrievable exact-source v1.1 compatibility report with four SDK blob SHAs, runtimes, suite hash, and real-collector result.
- Remaining Issue #247 acceptance includes deterministic before/after-commit network/storage fault injection, process crash/restart and durable recovery, real-collector receipt persistence/replay, previous/current schema compatibility, and full W3C tracestate propagation. These must be implemented and verified before closing #247.
- No SDK package publication is authorized by this conformance work.


## Receipt conformance v1.1 — W3C tracestate extension

- The shared receipt contract and schema include optional, ordered tracestate metadata tied to a valid traceparent.
- Web, Node.js, Python, and Go test adapters exercise the same valid multi-vendor/multi-tenant fixture and duplicate-key rejection.
- Coverage includes empty members, empty header values, duplicate keys, key/value grammar, ASCII-only values, the 32-member limit, and the 512-character bound.
- This is conformance-harness evidence only; it does not claim production SDK receipt APIs, crash recovery, or real-collector persistence.
