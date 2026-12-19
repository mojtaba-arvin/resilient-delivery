# ADR 0014: Preserve originating W3C trace context in operation receipts

- **Status:** Proposed
- **Date:** 2026-12-19
- **Related:** [ADR 0012](0012-versioned-delivery-operation-receipts.md), Issue #247, PR #286

## Context

ADR 0012 defines the versioned operation receipt and permits optional W3C trace context. The collector now persists receipts durably, so the exact originating trace context must remain valid, readable across database upgrades, and stable across receipt revisions. The trace-flags byte must follow the W3C Trace Context Level 2 eight-bit lowercase hexadecimal field rather than accepting only the sampled bit values.

## Decision

1. Keep the receipt JSON schema at version 1. Add optional `tracestate` only when a valid `traceparent` is present; do not conflate receipt schema versioning with the collector's independent database schema version.
2. Validate `traceparent` version 00 with non-zero trace and parent IDs and an eight-bit lowercase hexadecimal trace-flags field. Validate `tracestate` using the W3C Level 2 key/value grammar, preserving its order and exact value; enforce the existing 32-member and 512-character bounds and reject duplicate keys.
3. Treat the receipt's trace context as an immutable snapshot of the originating operation. Later receipt revisions cannot rewrite `traceparent` or `tracestate`; downstream workers may create child spans without mutating the stored origin context.
4. Advance the DuckDB catalog independently to schema v4 using an additive v3-to-v4 migration that adds a nullable `tracestate` column. Keep the complete receipt JSON as the canonical serialized representation and persist the indexed column in the same transaction.
5. Preserve compatibility with legacy receipt JSON that omits `tracestate`; decode it as `None` without rewriting historical records.

## Alternatives considered

- **Restrict trace flags to `00` and `01`:** rejected because Trace Context Level 2 defines an eight-bit flags field, including the random trace ID bit.
- **Bump the receipt schema to v2:** rejected because the new field is optional and existing v1 records remain valid.
- **Allow workers to mutate the receipt's trace context:** rejected because the receipt represents the originating operation context; child spans have their own context.
- **Store trace state only in JSON:** rejected for the collector's indexed receipt table, which needs a typed nullable column while retaining JSON as the complete canonical record.

## Consequences

- Existing v1 receipts remain readable, while new receipts can preserve bounded W3C tracestate metadata.
- Database migration and receipt-schema compatibility remain separate concerns.
- A successful local persistence/reopen test does not prove process crash recovery during in-flight writes, durable queue recovery, or propagation through every production transport and worker boundary. Those remain explicit acceptance gates under Issue #247.
- No SDK package publication, stable SDK release, or collector OCI publication is authorized by this decision.

## Verification

- Validate accepted and rejected W3C trace-flags and tracestate vectors.
- Test immutable trace context across receipt revisions.
- Test v3-to-v4 migration, legacy JSON decoding, tenant-scoped readback, and persistence after database reopen.
- Keep process-kill recovery and before/after-commit fault injection as separate required tests under Issue #247.
