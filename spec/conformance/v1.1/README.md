# Cross-SDK conformance v1.1

This additive suite extends (and does not rewrite) the verified v1.0.0 configured-origin suite. It defines shared delivery-operation receipt revision vectors for Web, Node.js, Python, and Go.

## Contract and execution

- Suite: `1.1.0`; contract: `delivery-operation-receipt-v1`.
- Canonical vectors: `cases.json`. Adapters must consume these vectors rather than duplicate expected revisions, states, counters, or outcomes.
- The receipt lifecycle and privacy contract is defined by `../../delivery-receipt-v1.md` and `../../delivery-receipt-v1.schema.json`.
- Each adapter must exercise first-attempt, retry counter progression, accepted-to-delivered, expiry, duplicate acknowledgement, stale revision, and same-revision conflict, and strictly increasing update timestamps.
- Each adapter must also reject an all-zero W3C trace ID, duplicate tracestate keys, invalid tracestate syntax/bounds, and unknown/payload fields. Tracestate remains ordered and immutable across receipt revisions; empty values and empty list members are accepted.
- v1.0.0 remains independently reproducible; this suite does not supersede its exact-source report.

## Acceptance boundary

Passing this suite verifies only the tested receipt revision semantics and metadata validation for the exact adapter source SHAs and runtime versions in the generated report. It does not claim that each SDK exposes a production receipt storage or mutation API, does not prove tenant authorization, durable persistence, process-restart recovery, or real-collector receipt integration, and does not authorize package publication.
