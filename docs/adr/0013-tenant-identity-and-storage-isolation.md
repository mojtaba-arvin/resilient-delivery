# ADR 0013: Tenant identity and shared-storage isolation boundary

- Status: Accepted
- Date: 2026-12-17
- Issue: #245

## Context

The collector authenticates bearer credentials and maps them to stable server-configured tenant IDs. The production binary intentionally accepts exactly one credential and one local DuckDB volume. This is a safe single-tenant deployment boundary; it is not shared-process multi-tenant production support.

A token digest is not a durable tenant identity: rotating a credential must not change the tenant namespace or strand existing data. A caller-supplied tenant identifier is not trustworthy proof of identity.

## Decision

The router maps each configured credential to an explicit, stable tenant ID. The mapping is server-side configuration; requests cannot select or override their tenant. Credential material is hashed immediately, compared in constant time, and never persisted or logged. Each credential resolves to exactly one tenant. The production executable remains fail-closed unless exactly one credential is configured.

The shared-storage implementation is limited to one collector process and one local DuckDB database. It does not imply multi-writer, distributed-worker, replicated-storage, or horizontal-scaling support. Every queued work item carries the authenticated tenant ID. Every persisted observation and idempotency receipt is tenant-tagged. Tenant-scoped metrics, retention, and Parquet export use the same tenant boundary.

The shared in-process queue has a hard global capacity and each distinct configured tenant receives an admission quota of ceil((global channel capacity + one active worker slot) / distinct tenant count). A tenant cannot reserve another tenant's quota. Queue permits remain held until the worker drops the corresponding queued item after commit/failure, and are released when enqueue fails or the item is dropped. Tenant-facing metrics expose only that tenant's quota and pending count, never global queue occupancy.

## Actual HTTP API surface

The router currently exposes only these paths:

| Method | Path | Authorization and data boundary |
| --- | --- | --- |
| GET | /healthz | Public liveness response only; no tenant data |
| GET | /readyz | Public readiness response only; no tenant data |
| GET | /metrics | Requires a configured bearer credential; returns only that credential's tenant metrics |
| GET | /v1/operations/{operation_id} | Requires a configured bearer credential; returns only the latest receipt revision for that authenticated tenant. Missing and cross-tenant IDs both return 404. |
| POST | /v1/telemetry/batches | Requires a configured bearer credential; tenant identity is resolved server-side and carried into queue/storage |

The only operation-facing route is the read-only GET /v1/operations/{operation_id} lookup. It resolves tenant identity from the bearer credential, returns the latest receipt revision for that tenant, and returns the same 404 response for a missing ID and an ID owned by another tenant. Receipt writes remain internal to the storage/worker API. There are no public receipt-write, acknowledge, replay, enumerate, administrative, deletion, or audit-query endpoints. The integration suite asserts that these unimplemented management paths remain absent (404). Any future route must resolve the authenticated tenant and scope every lookup, mutation, response, and audit event before it can be enabled.

The request schema rejects unknown fields, including caller-supplied tenantId; a request cannot switch tenant context by adding a body field. Unauthenticated and unknown credentials are rejected on both existing data-bearing routes.

## Backup, restore, and audit boundary

Backup and restore operate on the complete DuckDB file while the collector is stopped and database connections are closed. They are privileged operator-level filesystem operations, not tenant-facing API actions. A backup therefore contains all tenant namespaces in that database; it must be protected and restored as a whole-volume artifact. This release does not claim per-tenant backup, selective restore, tenant deletion, or a tenant-accessible backup API.

The backup/restore integration test writes two tenants into the same database, uses the same idempotency key in both namespaces with different payload digests, backs up the database, removes the source records, restores the backup, and verifies that both tenant observation sets and their independent receipts are preserved.

A batch receipt is durable idempotency evidence (tenant ID, key, payload digest, accepted time), not an immutable security audit log. Receipts are tenant-scoped and are deleted by the same tenant-scoped retention operation as old observations. This version has no tenant-facing audit log/query or administrative mutation surface. Host-level backup/restore, filesystem access, and operator actions remain under the deployment operator's external audit and access-control responsibilities. Do not describe batch receipts as a complete audit trail.

## Fail-closed rollout

- Existing deployments continue in single-tenant mode.
- Legacy observations and receipts are migrated into the explicit legacy tenant namespace; migration preserves existing records.
- Shared-storage multi-tenant production mode remains disabled until its full acceptance matrix, including lifecycle/recovery and adversarial isolation requirements, is complete.
- Missing, duplicate, malformed, or ambiguous credential-to-tenant mappings prevent startup.
- A failed migration prevents startup; no implicit reassignment or destructive reset is allowed.

## Threat boundaries

The verified boundary covers authenticated identity resolution, request authorization, queue messages, idempotency namespaces, persistent rows, background retention, exports, metrics, and resource quotas. Rate limiting alone is not isolation. Random or guessed operation IDs are not authorization. Tenant IDs are never accepted as proof of identity from request bodies or query parameters.

The current product exposes only tenant-scoped read-only operation receipt lookup; it has no public receipt-write, acknowledge, replay, enumerate, administrative, deletion, or audit-query API. Operation IDs are never authorization credentials, and cross-tenant lookup is indistinguishable from absence. Any future write or administrative surface remains gated by tenant-scoped authorization and adversarial tests. The local adapter is not SSO or distributed identity federation. TLS termination, host filesystem permissions, backup protection, operator audit, and credential lifecycle remain deployment responsibilities.

## Consequences

The database schema and persistence APIs require explicit tenant IDs for tenant-owned records. Compatibility wrappers bind to the legacy tenant and cannot bypass authenticated request identity in HTTP handlers. The router and storage layer can exercise multiple tenants in integration tests, but the production binary remains single-tenant until the remaining production enablement and recovery criteria are accepted. No shared-process multi-tenant production support may be claimed before then.
