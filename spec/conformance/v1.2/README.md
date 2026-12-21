# Cross-SDK transport failure conformance v1.2

This additive suite extends the independently reproducible receipt vectors in `../v1.1/cases.json`; it does not rewrite or replace v1.0.0 or v1.1.0 evidence.

## Shared transport matrix

- Suite: `1.2.0`.
- Canonical vectors: `transport.json`.
- All four adapters (Web, Node.js, Python, and Go) consume the same retryable and terminal HTTP status lists.
- Each retryable status must fail over exactly once to the configured second origin and return the shared success status for both safe GET and idempotent POST requests using the shared key.
- Each terminal status must be returned without failover.
- The configured attempt count is bounded and deterministic; tests inject zero-delay sleepers where the SDK exposes that seam.
- The existing idempotency-key safety tests remain required for replaying non-idempotent requests.

## Acceptance boundary

Passing this matrix verifies transport status classification and bounded failover for the exact SDK source SHAs and runtimes in the report. It does not claim delivery-receipt persistence, process restart recovery, tenant authorization, or real-collector receipt integration. Those Issue #247 gates remain separate.
