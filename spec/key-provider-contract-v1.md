# Key-provider contract v1

Status: implemented on the Issue #337 branch; production deployment acceptance remains separate.

## Version and wire compatibility

- Provider contract version: `KEY_PROVIDER_CONTRACT_VERSION = 1`.
- Signed envelope wire format remains v1 and Ed25519-only.
- The envelope signature remains a 64-byte Ed25519 signature encoded as base64url without padding. A provider-specific signature prefix is never written into the envelope.
- The provider contract does not change canonical payload bytes, tenant binding, or payload-identity/idempotency semantics.

## Interfaces

- `SigningKeyProvider::sign(tenant_id, key_id, algorithm, message)` returns a `ProviderSignature`.
- The returned key ID, tenant ID, and algorithm must exactly match the request. A mismatch fails closed.
- `VerificationKeyProvider::verify(...)` verifies the canonical frame. Local providers resolve a public key and use Ed25519 locally. Remote providers may override verification and keep all key material inside the KMS/HSM.
- `SignedEnvelope::sign` creates the existing v1 envelope using a provider; `SignedEnvelope::verify` verifies it using a provider.

## Key identity and lifecycle

A provider key record binds one globally unique `keyId` to one `tenantId`, one algorithm, and a provider-side key identity. A Transit `keyName` cannot be shared across tenants. A key ID is never reused.

- `active=true`: eligible for new signatures.
- `active=false, revoked=false`: verification-only overlap key.
- `revoked=true`: signing and verification are rejected.
- Unknown key, wrong tenant, unsupported algorithm, and invalid signature fail closed.
- Provider timeout, permission/configuration failure, malformed response, or identity mismatch fails closed as provider unavailability/misconfiguration.

For the Vault adapter, `keyName` and `keyVersion` identify a Transit key. Ed25519 generations use distinct Transit key names and distinct key IDs; keep the old ID inactive/non-revoked for overlap, then set it revoked in the rolled-out config. The adapter also honors Vault `min_encryption_version` and `min_decryption_version` when the selected Transit key type exposes multiple versions.

## Error mapping

- Unknown, revoked, cross-tenant, unsupported, or invalid signatures return HTTP 401 `invalid_signature`.
- Provider unavailable, provider misconfigured, or provider identity mismatch returns HTTP 503 `signing_unavailable` and increments `key_provider_errors_total`.
- When `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true`, startup verifies that the configured tenant has an active key and that Vault can resolve its metadata. Startup fails before listening if it cannot.

## Secret handling

- Production private keys remain inside Vault/HSM. The collector's Vault token is injected at runtime from a secret manager.
- The Vault token is never serialized, logged, included in metrics, or written to DuckDB/Parquet.
- The collector's Vault policy needs read access to the named Transit key metadata and update access to its verify endpoint. It does not need sign access.
- Producer-side signers need update access to the named sign endpoint, not broad Vault administration.
- The local seed-backed provider is for tests and local development only. Its seed is passed in memory and its Debug output is redacted.

## Evidence boundary

The deterministic unit tests use an in-process HTTP mock and ephemeral Ed25519 keys; they prove adapter contract behavior without a paid account or committed production credentials. They do not prove that a production Vault cluster, HSM, policy, TLS trust chain, backup, or operational rotation process has been deployed. Production acceptance requires a separately recorded live Vault integration and security review.
