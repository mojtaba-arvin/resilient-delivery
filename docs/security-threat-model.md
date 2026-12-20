# Security Threat Model

## Scope and assets

Assets: bearer credentials, minimized delivery observations, signed policy bundles, durable DuckDB data, Parquet exports, and release artifacts.

Trust boundaries:
1. Browser application to configured API origins.
2. Browser SDK to the telemetry collector.
3. OTLP gateway to the JSON adapter and collector.
4. Collector process to local DuckDB and Parquet storage.
5. Operator to deployment secrets, backups, and policy-signing keys.

## Threats and controls

| Threat | Existing control | Remaining validation |
|---|---|---|
| Credential disclosure | Bearer values are hashed before collector storage; adapter does not log payloads | Secret scanning and deployment secret rotation |
| Replay / duplicate batches | Transactional receipts scoped by token digest and idempotency key | Live-process concurrent replay and SIGKILL/restart recovery are covered by integration tests; continue exercising storage-failure paths |
| Payload abuse | 64 KiB body limit, 100-event limit, strict schema | Sustained load and queue saturation tests |
| Queue exhaustion | Bounded Tokio queue and 503 backpressure | Fault-lab recovery test |
| Policy tampering | Ed25519 verification and monotonic version store | Key compromise and rotation drill |
| Container compromise | Non-root, read-only filesystem, dropped capabilities, no-new-privileges | Runtime image scan and host hardening |
| Network interception | Loopback-only Compose exposure; TLS expected at trusted ingress | Deploy and verify an actual TLS ingress |
| Cross-tenant data exposure | Distinct token digests and per-token quotas; idempotency namespace scoped per token | **Shared-storage multi-tenant mode disabled**: production startup rejects more than one distinct tenant ID; multiple credentials for the same stable tenant are permitted only for an operator-managed rotation overlap; use one collector/storage volume per tenant |

## Tenant-isolation boundary

The production binary fails closed unless credentials resolve to exactly one distinct tenant ID. Multiple bearer tokens may map to that same tenant only to support a planned rotation overlap; credentials for different tenant IDs remain rejected. The library router can be instantiated with multiple tenant identities for isolated tests, but the deployable service does not support shared-storage multi-tenancy. For untrusted tenants, deploy one collector process and storage volume per tenant. Tenant-scoped storage, authorization, and metrics remain future work before shared-storage multi-tenancy can be enabled.

## Operational requirements

- Supply secrets through the deployment secret manager; never commit `.env` files.
- Terminate TLS at a trusted ingress and restrict ingress to authenticated clients.
- Restrict DuckDB and Parquet volume permissions; encrypt backups at rest.
- Test restore into a clean environment and compare row counts and checksums.
- Rotate bearer tokens using the same-tenant overlap procedure below; rotate policy signing keys separately with their own verification and rollback controls.
- Pin production container images by digest and review dependency advisories before release.

## Release-blocking findings

A Stable release must not claim tenant isolation, native OTLP protobuf/gRPC in the Rust collector, or verified TLS until the relevant deployment and security tests pass. The OTLP gateway is a separate component. The current multi-token feature is quota separation, not a complete tenant security boundary.


## Dependency advisory exception

The collector upgrades the DuckDB Rust client to the 1.5.6 line and resolves `arrow-data` to 58.4.2, above the patched version for RUSTSEC-2026-0442. Arrow's `arrow-array` crate depends on `chrono` normally for timestamp handling; this is not the optional DuckDB `chrono` feature and cannot be disabled independently while retaining this Arrow stack. RustSec marks `chrono` as unmaintained and reports no fixed release (RUSTSEC-2026-0543). This is an explicit maintenance-risk acceptance: chrono remains in the compiled normal dependency graph through Arrow's timestamp implementation; it is not claimed to be absent or optional at the Arrow layer. CI records the reverse dependency path with `cargo tree --invert chrono --edges normal` and ignores only this exact advisory ID. No Arrow advisory is ignored. Revisit this exception if Arrow removes or replaces the dependency or RustSec updates the advisory.


## Same-tenant bearer credential rotation

The collector permits old and new bearer tokens to map to one stable tenant ID during an operator-managed overlap. This is not shared-storage multi-tenant support and does not change the tenant namespace.

1. Generate a new high-entropy token of at least 32 characters and add it beside the old token in `COLLECTOR_TENANT_CREDENTIALS`, using the same `tenant_id` for both.
2. Roll/restart the collector. Both credentials now resolve to the same tenant namespace.
3. Migrate clients to the new token and verify authenticated requests and tenant-scoped metrics. Do not log tokens.
4. Remove the old token from configuration and roll/restart again. Verify the old token receives HTTP 401 and the new token remains valid.
5. Record completion and revocation in the deployment secret manager/audit system.

This is a manual, bounded overlap: the collector does not hot-reload credentials or enforce an automatic overlap deadline. On migration failure, temporarily restore both same-tenant credentials. Never restore a known-compromised token. This implementation does not supply an immutable in-product audit trail, KMS integration, at-rest encryption, or signing-key rotation.
