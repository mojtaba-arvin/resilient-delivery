# Security Threat Model

## Scope and assets

Assets: bearer credentials, minimized delivery observations, signed policy bundles, durable DuckDB data, Parquet exports, and release artifacts.

Trust boundaries:
1. Browser application to configured API origins.
2. Browser SDK to the telemetry collector.
3. OTLP gateway to the JSON adapter and collector.
4. Collector process to local DuckDB and Parquet storage.
5. Operator to deployment secrets, backups, policy-signing keys, and producer delivery-signing keys.

## Threats and controls

| Threat | Existing control | Remaining validation |
|---|---|---|
| Credential disclosure | Bearer values are hashed before collector storage; adapter does not log payloads | Secret scanning and deployment secret rotation |
| Replay / duplicate batches | Tenant-scoped transactional idempotency; signed envelope canonical digest is stable across key rotation | General bounded replay windows and expiry beyond the existing idempotency/retention contract remain open |
| Payload abuse | 64 KiB body limit, 100-event limit, strict schema | Sustained load and queue saturation tests |
| Queue exhaustion | Bounded Tokio queue and 503 backpressure | Fault-lab recovery test |
| Policy tampering | Ed25519 verification and monotonic version store | Key compromise and policy-signing rotation drill |
| Delivery-message forgery | Ed25519 signed telemetry envelope v1 is verified before rate-limit/queue admission; tenant-bound key IDs use either the static keyring or the optional Vault Transit provider; provider failures fail closed | Live Vault deployment/policy/TLS/backup and operational rotation evidence remain unverified; producer-side SDK signing callbacks and broader consumer/destination authorization remain open |
| Container compromise | Non-root, read-only filesystem, dropped capabilities, no-new-privileges | Runtime image scan and host hardening |
| Network interception | SDKs and the dashboard reject plaintext remote origins (loopback is the explicit development exception); public Caddy TLS ingress rejects the unsigned telemetry route | Deploy and verify an actual TLS ingress and operator-provided signing keyring |
| Cross-tenant data exposure | Distinct token digests and per-token quotas; idempotency namespace scoped per token | **Shared-storage multi-tenant mode disabled**: production startup rejects more than one distinct tenant ID; multiple credentials for the same stable tenant are permitted only for an operator-managed rotation overlap; use one collector/storage volume per tenant |

## Tenant-isolation boundary

The production binary fails closed unless credentials resolve to exactly one distinct tenant ID. Multiple bearer tokens may map to that same tenant only to support a planned rotation overlap; credentials for different tenant IDs remain rejected. The library router can be instantiated with multiple tenant identities for isolated tests, but the deployable service does not support shared-storage multi-tenancy. For untrusted tenants, deploy one collector process and storage volume per tenant. Tenant-scoped storage, authorization, and metrics remain future work before shared-storage multi-tenancy can be enabled.

## Signed delivery envelope v1

The collector accepts a versioned Ed25519 envelope at `POST /v1/telemetry/signed-batches`. The bearer token authenticates the tenant; the envelope signature binds the canonical telemetry payload to both that tenant and a configured key ID. Verification occurs before queue admission. Unknown keys, revoked keys, cross-tenant use, invalid signatures, and tampered payloads are rejected without enqueueing.

The canonical bytes are a domain-separated binary frame defined in `spec/delivery-envelope-v1.md`; they do not depend on raw JSON whitespace or property ordering. `COLLECTOR_SIGNING_KEYS` contains public keys only in the default static mode. The optional `vault_transit` provider accepts a versioned `COLLECTOR_VAULT_TRANSIT_CONFIG`, a runtime-injected `VAULT_TOKEN`, and `VAULT_ADDR`; Vault retains private keys and performs remote signing/verification. The collector requires only key metadata read and signature verify permissions. Key IDs remain tenant-bound; one active key signs while inactive, non-revoked keys verify during overlap. Ed25519 generations use distinct Transit key names. Config-level revocation takes effect on collector rollout; Vault-side version retirement is checked on each request where supported. `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true` verifies an active key at startup and disables the unsigned route for direct deployments. The public Caddy TLS profile also denies unsigned telemetry. The loopback-bound host port and internal Compose network retain the unsigned route as an explicit local/trusted-network exception.

The local seed-backed provider is for tests/development only. The Vault adapter's CI tests use an in-process mock and ephemeral keys; they do not prove that a production Vault cluster, HSM, TLS policy, backup, or rotation process is deployed. The SDKs do not yet expose producer signing callbacks. Producers using public ingress must implement the v1 canonicalization/signing contract. This addresses the external key-custody portion of Issue #246; broader producer SDK and consumer/destination authorization work remains open.

## Operational requirements

- Supply secrets through the deployment secret manager; never commit `.env` files.
- Terminate TLS at a trusted ingress and restrict ingress to authenticated clients. The public Caddy profile denies unsigned `/v1/telemetry/batches`; remote producers use `/v1/telemetry/signed-batches`.
- The browser dashboard sends its bearer token only to HTTPS collector endpoints; plaintext HTTP is allowed only for loopback development. The token remains in page memory and is not persisted.
- Restrict DuckDB and Parquet volume permissions; encrypt backups at rest.
- Test restore into a clean environment and compare row counts and checksums.
- Rotate bearer tokens using the same-tenant overlap procedure below; rotate delivery signing keys with `docs/security/delivery-signing-key-rotation.md`; rotate policy signing keys separately with their own verification and rollback controls.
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

This is a manual, bounded overlap: the collector does not hot-reload credentials or enforce an automatic overlap deadline. On migration failure, temporarily restore both same-tenant credentials. Never restore a known-compromised token. This implementation does not supply an immutable in-product audit trail, KMS integration, or at-rest encryption. Delivery signing-key overlap and revocation are supported by the static and Vault Transit providers and the separate rotation runbook; no live production KMS/HSM deployment is claimed.
