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
- **Conformance-verified:** all applicable v1 shared cases pass for all implemented adapters, runtime-specific non-applicability is documented, the real-collector E2E case passes, and CI publishes an exact-source compatibility report.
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


## Receipt conformance v1.1 — implementation in progress

- Additive suite: `spec/conformance/v1.1/cases.json`, suite version `1.1.0`; v1.0.0 fixtures and its exact-source report remain unchanged.
- Shared receipt vectors cover first attempt, retry metadata, accepted-to-delivered, expiry, duplicate acknowledgement, stale revision, and conflicting same-revision updates. Traceparent and payload-exclusion checks are included.
- PR [#264](https://github.com/mojtaba-arvin/resilient-delivery/pull/264) wires Web, Node.js, Python, and Go adapter tests to the same vectors. Do not mark v1.1 conformance-verified until exact-source CI passes and the generated compatibility report records all four SDK blob SHAs, runtimes, suite hash, and collector integration result.
- This initial suite does not yet prove crash/restart recovery, deterministic before/after-commit failures, receipt persistence in the real collector, previous/current schema compatibility, or full W3C tracestate propagation. Those remain open under Issue #247 and related #243/#244.
