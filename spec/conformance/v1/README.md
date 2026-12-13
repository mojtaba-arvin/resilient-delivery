# Cross-SDK conformance v1

This directory is the single source of truth for shared delivery-contract cases. Language adapters read `cases.json`; they must not copy expected statuses, retry counts, limits, or case applicability into independent fixtures.

## Execution

- Web: `sdk-web/test/conformance.test.ts`
- Node.js: `sdk-node/conformance.test.mjs`
- Python: `sdk-python/tests/test_conformance.py`
- Go: `sdk-go/conformance_test.go`

A change to any implemented SDK or this directory selects all four adapters in CI. The compatibility-report job runs only after Web/Node, Python, and Go suites pass.

## Runtime-specific applicability

- Python's synchronous `urllib` API has no request-scoped cancellation primitive. Its bounded socket timeout is still tested; `cancel.caller` is not applicable.
- Node and Python deliberately do not emit SDK-managed telemetry. The application owns telemetry consent and delivery; their telemetry adapter is therefore not applicable. Web callback telemetry and Go's explicit-consent queue are tested against the same schema limits.
- Retry implementations may reject an unsafe/non-replayable request before network I/O or send it once. The shared guarantee is that it is never replayed; adapters use the shared `maxNetworkCalls` and `preflightRejectAllowed` expectation.
- Backoff algorithms and route-selection order are runtime-specific. The suite asserts bounded attempts and configured-origin containment, not identical timing or selection order.

## Compatibility boundary

A passing report proves only the listed SDK source revisions and runtime versions against this suite version. It does not imply package publication, stable release, mobile compatibility, or owner-workstation acceptance.
