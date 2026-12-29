# ADR 0017: External signing-key providers

- Status: Proposed
- Date: 2026-12-29
- Issue: #337
- Depends on: ADR 0016 and replacement PR #349

## Context

The signed-envelope v1 foundation verifies tenant-bound Ed25519 messages through a replaceable verification provider, but its initial static keyring does not provide external private-key custody or remote signing. Production deployments must not embed producer private keys in source, images, databases, telemetry, or logs. Rotation also needs an explicit overlap and revocation boundary, while tests must not require a paid cloud account or committed credentials.

## Decision

Introduce provider contract v1 while keeping the signed-envelope v1 wire format unchanged.

- Define `SigningKeyProvider` and extensible `VerificationKeyProvider` contracts. A local provider signs with an in-memory seed and verifies with its derived public key; the seed is never logged.
- Add a HashiCorp Vault Transit adapter for Ed25519 signing and verification. Vault retains the private key and performs both operations; the envelope continues to carry the raw 64-byte signature in its existing base64url form.
- Version the provider configuration with `schemaVersion: 1`; validate key IDs, tenant binding, key name/version, and a single active signing key per tenant.
- Retain inactive, non-revoked key IDs for overlap. Reject revoked keys and enforce Vault `min_encryption_version` for signing and `min_decryption_version` for verification.
- The collector's verification path reads Vault key metadata and verifies remotely on every signed request; producer signing calls the configured Vault sign endpoint directly so producer tokens need only the named sign permission. Vault enforces its configured minimum signing version. Run the blocking HTTP client on Tokio's blocking pool with a bounded timeout, redirects disabled, environment proxies disabled, HTTPS required except loopback development, and bounded response size.
- Require only key metadata read and signature verify permissions for the collector. Producer signers receive only the named sign permission.
- Fail startup when signed envelopes are required but the configured tenant has no usable active Vault key. At runtime, provider failures return 503 and do not admit or persist the batch.
- Keep production KMS acceptance distinct from mock-backed CI evidence. The adapter tests use an in-process mock and ephemeral test keys; no paid account or production credential is needed.

## Alternatives considered

- Static public-key files alone: retained for local/simple deployments, but they do not provide remote signing or private-key custody.
- AWS KMS: viable, but would introduce a paid-account dependency for live integration evidence.
- PKCS#11-only HSM adapter: viable for on-premises deployments, but requires a specific hardware or emulator contract. It can be added behind the same provider interface later.
- Exporting Vault public keys and verifying locally: rejected for this adapter because Vault's standard Transit verify endpoint keeps the key operation within the provider and provides an immediate version/revocation check.
- Changing the envelope signature format to include a Vault-specific prefix: rejected because it would break the existing v1 wire contract. The adapter translates the Vault prefix at the provider boundary.

## Consequences

The collector can use Vault as a remote verifier without receiving producer private keys or public-key bytes. The adapter reads the Vault token once at process startup; auth renewal and live token reload are intentionally outside contract v1, so deployments must roll the collector before token expiry. The local provider preserves reproducible development/testing. Provider errors are separately observable through `key_provider_errors_total`; unavailable or misconfigured providers fail closed with HTTP 503.

This decision does not claim that a production Vault cluster or HSM has been deployed. Live Vault policy, TLS, backup, disaster-recovery, and operational acceptance remain deployment evidence.
