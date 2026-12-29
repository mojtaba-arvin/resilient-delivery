# ADR 0016: Signed delivery envelope verification

- Status: Accepted
- Date: 2026-12-21
- Issue: #246

## Context

Bearer tokens authenticate a tenant but do not prove that a specific producer created an individual telemetry payload. TLS protects transport hops, but it does not provide durable message authenticity across trusted proxies, queues, or later replay. The collector already has tenant-scoped idempotency and hashed bearer-token storage; it needs a versioned message-signature boundary.

## Decision

Add a signed telemetry envelope v1 and verify it before rate-limit admission, queue admission, or persistence.

- Use Ed25519 for envelope v1, with explicit `schemaVersion`, `keyId`, and `algorithm` fields.
- Resolve public keys through a replaceable `VerificationKeyProvider`; the initial implementation is an environment-configured `StaticKeyring`.
- Bind each key to exactly one tenant and include the authenticated tenant ID and key ID in the signed canonical frame.
- Use a domain-separated binary canonical encoding rather than signing raw JSON text.
- Permit multiple active key IDs per tenant for rotation overlap; reject revoked keys and duplicate key IDs.
- Keep producer private keys outside the collector and repository.
- Expose `POST /v1/telemetry/signed-batches`; optionally require signatures for all direct ingress with `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true`.
- The public Caddy TLS profile denies the legacy unsigned batch endpoint. Loopback and internal Compose traffic retain the explicit local-development exception.

## Alternatives considered

- Signing raw JSON bytes: rejected because whitespace and member ordering make signatures dependent on serializer details.
- HMAC: rejected for producer verification because a shared secret would have to be distributed to the collector and every verifier.
- TLS-only: rejected as the sole authenticity control because TLS terminates at proxies and does not bind a durable payload to a producer key.
- Hard-coded key files: rejected because key custody and rotation must remain external to the application image.

## Consequences

The collector can reject forged, tampered, unknown-key, revoked-key, and cross-tenant envelopes before queue admission. Idempotency hashes canonical payload bytes, so key rotation does not alter payload identity. The public TLS profile requires signed requests; local loopback/internal Compose remains compatible with unsigned development traffic.

The initial static keyring is not a production KMS integration. Issue #337 and ADR 0017 add a versioned external provider contract and a Vault Transit adapter; this does not claim that a production Vault cluster has been deployed. This ADR does not complete Issue #246: at-rest encryption and backup-key custody, a durable tamper-evident audit trail, general replay windows, full retention/deletion across backups, and consumer/destination authorization remain open.
