# Signed Delivery Envelope v1

## Purpose

This contract authenticates a telemetry batch before it enters the collector queue. Bearer authentication identifies the tenant; the envelope signature proves that an authorized producer holding the matching private key created the payload. The collector stores only public verification keys.

## Endpoint and envelope

Send a JSON envelope to `POST /v1/telemetry/signed-batches` with the tenant's normal bearer token:

```json
{
  "schemaVersion": 1,
  "keyId": "producer-2026-a",
  "algorithm": "Ed25519",
  "payload": {
    "schemaVersion": 1,
    "events": [
      {
        "schemaVersion": 1,
        "routeIndex": 2,
        "outcome": "success",
        "durationMs": 125,
        "status": 200
      }
    ]
  },
  "signature": "<base64url-without-padding>"
}
```

The signature is the 64-byte Ed25519 signature encoded as base64url without padding. Unknown envelope fields are rejected. The envelope schema version and algorithm name are explicit; future algorithms require a new stable algorithm code and test vectors.

## Canonical signing bytes

The signature is **not** over the incoming JSON text. It is over this deterministic, domain-separated binary frame. This avoids dependence on JSON whitespace, member order, or serializer formatting.

All integers are unsigned big-endian. Strings are UTF-8 and prefixed by a u16 byte length.

1. ASCII domain separator `resilient-delivery.signed-envelope\0`.
2. One byte envelope schema version (`1`).
3. One byte algorithm code (`1` = Ed25519).
4. Length-prefixed authenticated `tenantId`.
5. Length-prefixed `keyId`.
6. One byte payload `schemaVersion`.
7. Four-byte event count.
8. For each event, in payload order:
   - one byte event `schemaVersion`;
   - one byte `routeIndex`;
   - one byte outcome code (`1` = success, `2` = network_error, `3` = http_error);
   - four-byte `durationMs`;
   - one byte status marker (`0` = absent, `1` = present);
   - when present, two-byte HTTP status.

Tenant and key identifiers must be 1–128 ASCII characters from `A-Z`, `a-z`, `0-9`, `.`, `_`, and `-`. The payload retains the telemetry v1 limits: 1–100 events, route index 0–31, duration at most 600000 ms, and optional status 100–599.

The tenant ID is included in the signed bytes. A signature created for one tenant therefore cannot be replayed under another tenant, even if a public key is accidentally configured for both.

## Key resolution and rotation

`COLLECTOR_SIGNING_KEYS` is a JSON array of public-key records:

```json
[
  {
    "keyId": "producer-2026-a",
    "tenantId": "tenant-a",
    "algorithm": "Ed25519",
    "publicKey": "<base64url-32-byte-public-key>",
    "revoked": false
  }
]
```

The collector accepts multiple key IDs for one tenant so producers can rotate with an overlap window. A key marked `revoked: true` is rejected immediately after the configuration is loaded. Duplicate key IDs, unsupported algorithms, malformed public keys, and invalid identifiers fail startup. Private keys never belong in this configuration.

The implementation exposes a `VerificationKeyProvider` interface. The current `StaticKeyring` loads public keys from environment configuration; it is not a KMS integration.

## Verification and failure behavior

Verification happens after bearer authentication and before rate-limit admission, queue admission, or persistence.

| Condition | HTTP result | Queue side effect |
|---|---:|---|
| Valid signature, active key, matching tenant | 202 after durable acknowledgement | One batch may be queued |
| Malformed envelope JSON | 400 `invalid_batch` | None |
| Unknown, revoked, or wrong-tenant key | 401 `invalid_signature` | None |
| Invalid signature encoding or signature | 401 `invalid_signature` | None |
| Unsupported envelope schema or algorithm | 401 `invalid_signature` | None |
| No verification key provider configured | 503 `signing_unavailable` | None |
| Unsigned legacy route while signed ingress is required | 403 `signed_envelope_required` | None |

The public Caddy TLS profile rejects the unsigned `/v1/telemetry/batches` route. The loopback-bound host port and the internal Compose network retain the unsigned route for local development and trusted in-process adapters. Direct deployments can set `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true`; startup then fails if no signing public key is configured.

## Idempotency and replay

The existing `Idempotency-Key` remains tenant-scoped. For signed requests, the stored request digest is SHA-256 over a payload-identity frame: ASCII domain separator `resilient-delivery.telemetry-payload\\0`, followed by the payload portion of the canonical signing frame (payload schema version, event count, and ordered event fields). It excludes the tenant and signing key identifiers, which are already bound by authentication and the signature frame. The tenant-scoped receipt key provides namespace isolation. A producer can therefore rotate signing keys without changing the payload identity or creating a second operation. Reusing the same tenant-scoped idempotency key with a different payload remains a conflict.

This contract does not claim a general-purpose replay window beyond the collector's existing idempotency and retention semantics. A broader expiry/replay ledger remains part of Issue #246.

## Producer responsibilities

Producers must keep private signing keys outside the repository and application logs, use a unique key ID per rotation generation, sign the exact canonical frame above, and send the signature with the authenticated tenant's bearer token. The collector does not generate or export producer private keys. The current SDKs enforce HTTPS for remote origins; SDK-managed signing callbacks are a separate follow-up and are not claimed by this verifier implementation.
