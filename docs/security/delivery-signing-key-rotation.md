# Delivery signing-key rotation runbook

## Key custody

- Production producer private keys remain inside an approved KMS/HSM. The first remote adapter is HashiCorp Vault Transit with Ed25519 keys.
- The collector receives a short-lived/least-privilege Vault token at runtime through `VAULT_TOKEN`; inject it from the deployment secret manager. Never place the token in source control, Compose files, container layers, telemetry, database records, metrics, or logs.
- The collector's Vault policy needs `read` on the named `transit/keys/<key-name>` metadata path and `update` on `transit/verify/<key-name>`. It does not need `transit/sign` or Vault administration permissions.
- A producer signer needs `update` on the named `transit/sign/<key-name>` path. Do not share a broad administrator token between the collector and producers.

Example least-privilege collector policy (repeat the two paths for each key name retained during overlap):

```hcl
path "transit/keys/tenant-a-delivery-v1" {
  capabilities = ["read"]
}
path "transit/verify/tenant-a-delivery-v1" {
  capabilities = ["update"]
}
path "transit/keys/tenant-a-delivery-v2" {
  capabilities = ["read"]
}
path "transit/verify/tenant-a-delivery-v2" {
  capabilities = ["update"]
}
```

Example producer policy for the active generation only:

```hcl
path "transit/sign/tenant-a-delivery-v2" {
  capabilities = ["update"]
}
```

The local dev-server root token below is only a disposable local test credential; never use it in a deployed environment.
- The adapter disables redirects and environment proxies, uses a five-second request timeout, limits response bodies, and requires HTTPS except for loopback development.
- The local `LocalEd25519KeyProvider` accepts a seed in memory and is for tests/local development only. It is not a production key store. Its Debug representation redacts seed material.

## Provider configuration v1

Set:

- `COLLECTOR_SIGNING_KEY_PROVIDER=vault_transit`
- `VAULT_ADDR=https://vault.example.com:8200`
- `VAULT_TOKEN` from the deployment secret manager
- `COLLECTOR_VAULT_TRANSIT_CONFIG` to a JSON object conforming to [Vault Transit provider config v1](../../spec/vault-transit-provider-config-v1.schema.json).

Example configuration (contains identifiers only, no secrets):

```json
{
  "schemaVersion": 1,
  "mount": "transit",
  "keys": [
    {
      "keyId": "tenant-a-delivery-v1",
      "tenantId": "tenant-a",
      "keyName": "tenant-a-delivery-v1",
      "keyVersion": 1,
      "active": false,
      "revoked": false
    },
    {
      "keyId": "tenant-a-delivery-v2",
      "tenantId": "tenant-a",
      "keyName": "tenant-a-delivery-v2",
      "keyVersion": 1,
      "active": true,
      "revoked": false
    }
  ]
}
```

The configuration contract is versioned independently from the signed-envelope v1 wire format. Key IDs are globally unique, one Vault key name cannot be shared across tenants, and at most one key version per tenant may be active for new signing. Inactive, non-revoked versions remain available for verification overlap.

For production, set `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true`. Startup checks the active tenant key against Vault and fails before opening the listener if its metadata is unavailable, revoked, or incompatible. If signatures are optional, Vault errors still fail closed for the signed route with HTTP 503 `signing_unavailable`; no batch is admitted or persisted. `key_provider_errors_total` records provider availability/configuration failures without exposing provider responses or credentials.

The legacy `COLLECTOR_SIGNING_KEYS` static public-key array remains the default when `COLLECTOR_SIGNING_KEY_PROVIDER=static`. Do not set it together with Vault mode.

## Local, no-paid-account validation

A local Vault OSS dev server is sufficient for manual integration validation; no paid external account is required. In a disposable terminal:

```sh
vault server -dev -dev-root-token-id=local-dev-token
```

In another terminal:

```sh
export VAULT_ADDR=http://127.0.0.1:8200
export VAULT_TOKEN=local-dev-token
vault secrets enable transit
vault write -f transit/keys/tenant-a-delivery type=ed25519
```

Use a local provider config with `schemaVersion: 1`, `mount: "transit"`, and a key entry mapping the current `keyVersion` to the tenant. Loopback HTTP is accepted only for local development. The CI adapter tests use an in-process Vault API mock and ephemeral Ed25519 keys; they do not claim that a production Vault cluster has been deployed.

## Planned rotation with overlap

1. Create a new Ed25519 Transit key name for each generation, for example `vault write -f transit/keys/tenant-a-delivery-v2 type=ed25519`. Do not assume the Transit `/rotate` endpoint applies to Ed25519 signing-only keys.
2. Read the new key metadata and record its `keyVersion` (normally version 1 for a newly created key name). Add a new, never-reused `keyId` mapped to the new `keyName` and `keyVersion`; set it `active: true`.
3. Keep the old key ID and old key name in the config with `active: false, revoked: false`. This preserves verification overlap while directing new signatures to the new key name.
4. For key types that support multiple versions, set Vault `min_encryption_version` to the selected signing version after producers have switched. Ed25519 rotation uses the new key name and the single active mapping instead.
5. Roll the collector with the updated versioned config. With signatures required, startup verifies the active key against Vault before accepting traffic.
6. Switch producers to the new key ID and verify signed ingestion plus a durable tenant-scoped receipt.
7. After the agreed overlap window and confirmation that no old-key traffic remains, set the old mapping `revoked: true` and roll the collector. The provider rejects that key ID immediately after the config rollout. For backends/key types with multiple versions, raising Vault `min_decryption_version` also revokes old versions immediately on the next verification without a cache refresh.

## Compromise, rollback, and recovery

- If a key is suspected compromised, revoke it immediately. Do not preserve an overlap window for a compromised key.
- If Vault is temporarily unavailable, signed requests receive 503 and are not acknowledged. Restore Vault connectivity and retry with the same idempotency key; the provider performs a fresh metadata lookup on each request.
- A non-compromise rollback may reactivate a previous version only when it remains valid and the incident owner has approved the rollback. Restore the previous active mapping and, if required, the prior `min_encryption_version`.
- Never lower `min_decryption_version` or re-enable a revoked/compromised key to recover traffic. If the old version is compromised, generate a new version and keep the retired version rejected.
- Preserve key IDs, Vault key name/version, and rotation timestamps in operational change records. Never record the Vault token, private key material, signature payloads, or raw provider response bodies.

## Error behavior

- Unknown, revoked, cross-tenant, unsupported, or invalid signatures return 401 `invalid_signature`.
- Provider timeout/unavailability, permission/configuration failure, malformed provider response, or provider identity mismatch returns 503 `signing_unavailable` and increments `key_provider_errors_total`.
- Provider errors never fall back to the static keyring or unsigned ingestion path.
