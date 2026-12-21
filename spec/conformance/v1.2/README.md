# Cross-SDK conformance v1.2.0

This additive suite extends the v1.1.0 receipt vectors without rewriting the v1.0.0 or v1.1.0 evidence. It contains two independently versioned inputs consumed by the SDK test adapters.

## Shared transport matrix

- Canonical vectors: `transport.json`.
- All four adapters (Web, Node.js, Python, and Go) consume the same retryable and terminal HTTP status lists.
- Each retryable status must fail over exactly once to the configured second origin and return the shared success status.
- The shared vector includes `X-Correlation-ID` and W3C `traceparent`/`tracestate` values; all four SDKs must preserve them unchanged across retries and failover.
- Each terminal status must be returned without failover.
- The configured attempt count is bounded and deterministic; tests inject zero-delay sleepers where the SDK exposes that seam.
- The existing idempotency-key safety tests remain required for replaying non-idempotent requests.

## Receipt validation and compatibility matrix

- Canonical vectors: `receipt.json`.
- All four SDK adapters consume the same transition, validation, and compatibility cases; the Rust collector also runs the shared validation/compatibility vectors.
- Transition cases cover applied, retry, duplicate acknowledgement, stale revision, same-revision conflict, revision gaps, immutable identity/context, terminal states, and monotonic counters.
- Validation cases cover required/unknown fields, normalized permanent-failure reasons, timestamp ordering, expiry ordering, retry/attempt bounds, trace context, and privacy-minimized payload shape.
- Compatibility cases prove that legacy schema-v1 receipts without trace context remain valid while current schema-v1 receipts with traceparent/tracestate are accepted under the additive contract.
- The compatibility report binds the exact receipt suite blob and all four adapter source blobs.

## Acceptance boundary

Passing this suite verifies deterministic cross-SDK contract behavior for the exact source SHAs and runtimes in the report. It does not claim delivery persistence, process restart recovery, tenant authorization, a general replay ledger, or real-collector receipt integration. Those Issue #243/#247 gates remain separate.
