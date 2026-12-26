# Delivery signing-key rotation runbook

## Key custody

- Generate Ed25519 producer key pairs outside the repository using an approved secret-management process.
- Keep private keys only in the producer's secret store or hardware-backed key provider. Never put private keys in `COLLECTOR_SIGNING_KEYS`, Compose files, source control, CI logs, or application logs.
- The collector receives only the 32-byte public key, base64url encoded without padding.
- Assign a new, never-reused `keyId` for every key generation.

## Planned rotation with overlap

1. Generate the new producer key pair and store its private key in the producer secret store.
2. Add the new public-key record to `COLLECTOR_SIGNING_KEYS` with the same `tenantId`, `algorithm: "Ed25519"`, and `revoked: false`. Keep the old public key active.
3. Restart or roll the collector and verify readiness. Startup rejects duplicate IDs, malformed public keys, and unsupported algorithms.
4. Switch producers to the new key ID. Send a signed test batch and verify a durable 202 acknowledgement and tenant-scoped receipt.
5. Confirm all producers have moved to the new key and that no old-key traffic remains for the agreed overlap window.
6. Mark the old key `revoked: true` or remove it from the keyring, then restart/roll the collector.
7. Verify an old-key request receives 401 `invalid_signature` and the new key continues to succeed.

## Compromise and rollback

- If a key is suspected compromised, revoke it immediately; do not preserve an overlap window for a compromised key.
- A rollback may restore a previous keyring only when the previous private key is not compromised and the incident owner explicitly approves the rollback.
- Never roll back by re-enabling a revoked or compromised key.
- Preserve key IDs in audit/change records, but never log private keys or full signed payloads.

## Configuration

`COLLECTOR_SIGNING_KEYS` is a JSON array of records with `keyId`, `tenantId`, `algorithm`, `publicKey`, and optional `revoked`. `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true` disables the unsigned legacy endpoint and requires at least one configured public key at startup.

The current implementation uses an in-memory static keyring loaded at startup. Dynamic KMS/HSM lookup, backup encryption-key custody, and key-provider integration for at-rest encryption are not implemented by this runbook.
