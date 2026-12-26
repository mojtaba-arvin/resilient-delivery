# ADR-0243: Versioned delivery operation receipts

- **Status:** Accepted (receipt contract and v1.2 conformance merged in PRs #307/#323; collector/worker recovery remains separately tracked under #247)
- **Date:** 2026-12-18; verification updated 2026-12-23
- **Related issues:** #243, #244, #247

## Context

The collector's HTTP 202 response acknowledges ingestion of a telemetry batch after its DuckDB transaction commits. Its batch idempotency receipt is not a portable, per-operation delivery lifecycle receipt. A consuming application needs to distinguish queueing, transport acceptance, actual delivery, terminal failure, and expiry without interpreting an ingestion acknowledgement as proof of delivery.

The operation-level receipt must be portable across SDKs and collector boundaries, tenant-scoped, durable, idempotently revisioned, and privacy-minimized. It must preserve enough correlation metadata to connect a receipt to the originating trace without storing payloads, authorization values, full URLs, IP addresses, or persistent device identifiers.

The existing receipt contract uses `schema_version: 1`. The conformance suite has its own independent version (`v1.1.0`); that suite version is not a receipt schema version. The collector stores operation receipts in DuckDB and exposes authenticated, tenant-scoped readback.

## Decision

1. **Keep operation receipts distinct from ingestion acknowledgements.** A batch HTTP 202 means the collector accepted the telemetry batch; it does not mean the underlying operation was delivered or processed by an application.

2. **Use a versioned, language-neutral receipt contract.** Each receipt has a stable tenant-scoped `operation_id`, schema version, producer/consumer identity, destination reference, timestamps, attempt/retry counters, normalized failure metadata, and correlation context. The lifecycle states are `queued`, `attempted`, `accepted`, `delivered`, `failed`, and `expired`. `accepted` is transport acceptance; `delivered` is the delivery boundary, not application-level business processing.

3. **Make receipt revisions deterministic and idempotent.** Revisions are sequential. Exact duplicate submissions are no-ops; older revisions are stale; skipped revisions and conflicting updates are rejected. Terminal states cannot transition back to active states. Identity and originating trace context remain immutable across revisions.

4. **Treat trace context as metadata, not payload.** `traceparent` must be syntactically valid and contain non-zero trace and parent IDs. Optional `tracestate` requires a valid `traceparent`, follows W3C Trace Context Level 2 key/value grammar, allows at most 32 list members and 512 characters, rejects duplicate keys, and is preserved unchanged as part of the receipt's originating context. A downstream worker may create child spans with updated trace context; it must not rewrite the originating receipt context.

5. **Keep receipt schema version and database schema version separate.** The receipt remains `schema_version: 1`; adding optional `tracestate` does not silently relabel the receipt as schema v2. The collector database advances independently to schema v4 with an additive v3-to-v4 migration that adds a nullable `tracestate` column. The full receipt JSON remains the canonical serialized record, and older JSON without the field deserializes as `tracestate: None`.

6. **Persist and retrieve receipts within tenant boundaries.** The collector writes the validated receipt JSON and indexed receipt fields in one DuckDB transaction. Readback is authenticated and tenant-scoped; cross-tenant lookup must not disclose whether another tenant's operation exists.

7. **Keep the contract portable and privacy-minimized.** Do not include request bodies, secrets, authorization headers, full URLs, IP addresses, or persistent device identifiers in receipts or telemetry. Keep application-specific business processing outside the shared delivery core.

## Alternatives Considered

- **Reuse the batch ingestion idempotency receipt.** Rejected because it acknowledges telemetry ingestion, not the lifecycle of an individual delivery operation.
- **Store trace state only inside opaque JSON.** Rejected for the collector's indexed receipt table because a nullable typed column supports explicit storage validation and future query needs while JSON remains the canonical record.
- **Bump the receipt schema to v2 for an optional field.** Rejected for this additive extension because the field is optional and old stored JSON can be read safely. This does not claim that every older SDK accepts unknown fields; previous/current SDK compatibility remains an explicit verification gate.
- **Allow trace context to change on receipt revisions.** Rejected because the receipt records the originating operation context. Downstream spans can carry their own child context without mutating the durable receipt.
- **Silently drop malformed tracestate.** Rejected because it would make cross-SDK conformance and audit behavior diverge. Invalid trace context is rejected at the receipt validation boundary.
- **Require an external database or tracing vendor.** Rejected because the local DuckDB-backed collector and W3C headers are sufficient for this repository-owned contract and its deterministic tests.

## Consequences

- The contract can be shared across Web, Node.js, Python, and Go without conflating ingestion success with delivery success.
- The collector's v3-to-v4 migration is additive. Existing rows receive a null `tracestate` column; old receipt JSON remains readable.
- The receipt's trace context is an immutable origin snapshot. Any propagation layer that creates a child span must use the child context for that hop while retaining the receipt's original context.
- Schema compatibility must still be demonstrated against supported previous/current SDK versions; adding an optional property does not by itself prove old clients tolerate it.
- Process crash/restart recovery, deterministic before/after-commit fault injection, and idempotent worker replay after a crash remain required work under #247.
- No SDK package publication, stable SDK release, or collector OCI publication is authorized by this ADR.

## Verification

- Validate the language-neutral JSON Schema and shared receipt vectors.
- PR #323's exact-head CI run [#50786860603](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/50786860603) passed the Web, Node.js, Python, and Go adapters against the additive v1.2.0 receipt suite. The `sdk-compatibility-report` artifact (#17430914586) binds 46 selected receipt/validation/compatibility cases per SDK, exact adapter/source blob SHAs, and tested runtime versions.
- The same exact-head run passed the collector, protocol, browser, container/Compose, and network-resilience suites. Its `network-fault-lab` artifact (#17430634253) records deterministic latency, partition, peer-reset, packet-loss, and idempotent-recovery scenarios.
- Main contains tenant-scoped receipt persistence/readback, additive v3-to-v4 migration, legacy JSON compatibility, and deterministic process termination before/after receipt commit with idempotent replay. PR #357 adds the real HTTP receipt readback-after-reopen integration case; exact-head CI is pending.
- PR #357 also extends the generated compatibility report to bind the shared v1.2 transport matrix and all four transport adapter test blobs. Until that PR's exact-head CI passes, the older report must not be described as binding the transport suite.
- Durable queue/worker restart recovery and idempotent worker replay remain separate acceptance gates under #247/#250/#252.
