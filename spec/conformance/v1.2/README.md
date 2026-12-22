# Cross-SDK transport failure conformance v1.2

This additive suite extends the independently reproducible receipt vectors in `../v1.1/cases.json`; it does not rewrite or replace v1.0.0 or v1.1.0 evidence.

## Shared transport matrix

- Suite: `1.2.0`.
- Canonical vectors: `transport.json`.
- All four adapters (Web, Node.js, Python, and Go) consume the same retryable and terminal HTTP status lists.
- Each retryable status must fail over exactly once to the configured second origin and return the shared success status.
- The shared vector includes `X-Correlation-ID` and W3C `traceparent`/`tracestate` values; all four SDKs must preserve them unchanged across retries and failover.
- Each terminal status must be returned without failover.
- The configured attempt count is bounded and deterministic; tests inject zero-delay sleepers where the SDK exposes that seam.
- The existing idempotency-key safety tests remain required for replaying non-idempotent requests.


## Receipt validation and compatibility matrix

- Canonical vectors: `receipt.json`.
- All four adapters consume the same transition, validation, and compatibility cases.
- Transition cases cover applied, retry, duplicate acknowledgement, stale revision, same-revision conflict, revision gaps, immutable identity/context, terminal states, and monotonic counters.
- Validation cases cover required/unknown fields, normalized permanent-failure reasons, timestamp ordering, expiry ordering, retry/attempt bounds, trace context, and privacy-minimized payload shape.
- Compatibility cases prove that legacy schema-v1 receipts without trace context remain valid while current schema-v1 receipts with traceparent/tracestate are accepted under the additive contract.
- The compatibility report binds the exact receipt suite blob and all four adapter source blobs.

## Acceptance boundary

Passing this matrix verifies transport status classification and bounded failover for the exact SDK source SHAs and runtimes in the report. It does not claim delivery-receipt persistence, process restart recovery, tenant authorization, or real-collector receipt integration. Those Issue #247 gates remain separate. Passing the receipt suite separately verifies deterministic cross-SDK contract behavior for the exact source SHAs and runtimes in the report; neither suite claims a general replay ledger. Issue #243 compatibility and production receipt persistence remain separate acceptance gates.
