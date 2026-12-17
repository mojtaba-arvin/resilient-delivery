# ADR 0013: Tenant identity and shared-storage isolation boundary

- Status: Accepted
- Date: 2026-12-17
- Issue: #245

## Context

The collector currently authenticates one bearer token per process. Its token digest is used to scope rate limits and idempotency keys, but observations and batch receipts do not carry a tenant identity. The production binary rejects multiple tokens. This is a safe single-tenant deployment boundary and must not be described as shared-process tenant isolation.

A token digest is not a durable tenant identity: rotating a credential would otherwise change the tenant namespace and strand existing data. A caller-supplied tenant identifier is also not trustworthy unless it is resolved from authenticated server-side configuration.

## Decision

The target local-authentication adapter maps each configured credential to an explicit, stable, opaque tenant ID. The mapping is server-side configuration; requests cannot select or override their tenant. Credential material is hashed immediately, compared in constant time, and never persisted or logged. Multiple credentials may map to the same tenant only when explicitly configured for credential rotation; one credential must resolve to exactly one tenant.

The first shared-storage implementation remains a single collector process and one local DuckDB database. It does not imply multi-writer, distributed-worker, replicated-storage, or horizontal-scaling support. Every queued work item carries the resolved tenant ID. Every persisted observation and idempotency receipt is tenant-tagged, and all tenant-facing query, metric, retention, export, and administrative paths must enforce the same tenant scope.

Global maintenance/export operations are privileged process-level operations and must not be exposed through tenant-facing endpoints. Tenant-facing metrics are computed from tenant-scoped data and queue accounting; aggregate metrics are reserved for a separately authorized operator surface. The shared in-process queue has a hard global capacity and each distinct configured tenant receives an admission quota of `ceil((global_channel_capacity + one active worker slot) / distinct_tenant_count)`. A tenant cannot reserve another tenant's quota. Queue permits remain held until the worker drops the corresponding queued item after commit/failure, and are released when enqueue fails or the item is dropped. Tenant-facing metrics expose only that tenant's quota and pending count, never global queue occupancy.

## Fail-closed rollout

- Existing deployments continue in single-tenant mode.
- Legacy rows are migrated into one explicit legacy tenant namespace; migration must preserve observation and idempotency data.
- Shared-storage mode remains disabled until storage migration, authenticated tenant mapping, queue propagation, tenant-scoped metrics/exports/retention, restart recovery, concurrency tests, and adversarial cross-tenant tests all pass.
- A missing, duplicate, malformed, or ambiguous credential-to-tenant mapping prevents startup.
- A failed migration prevents startup; no implicit reassignment or destructive reset is allowed.

## Threat boundaries

The isolation boundary covers authenticated identity resolution, request authorization, queue messages, idempotency namespaces, persistent rows, background maintenance, exports, metrics, and resource quotas. Rate limiting alone is not isolation. Random or guessed operation IDs are not authorization. Tenant IDs are never accepted as proof of identity from request bodies or query parameters.

The initial local adapter is not an SSO integration and does not provide distributed identity federation. TLS termination, host-level filesystem permissions, backup protection, and secret rotation remain deployment responsibilities.

## Consequences

The database schema and all persistence APIs must require an explicit tenant ID for tenant-owned records. Existing single-tenant APIs may remain as compatibility wrappers only when they bind to the legacy tenant and cannot be used to bypass authenticated request identity. No shared-process multi-tenant support may be claimed until issue #245 acceptance tests pass.
