# Rust telemetry collector

The collector is a privacy-minimized ingestion service backed by a durable DuckDB database. A Parquet snapshot is published on graceful shutdown.

## Contract

- `POST /v1/telemetry/batches` accepts JSON `{ "schemaVersion": 1, "events": [...] }`.
- Each event follows `spec/telemetry-v1.schema.json`: `schemaVersion`, `routeIndex` (0–31), `outcome`, `durationMs` (0–600000), and optional HTTP `status` (100–599).
- Unknown fields are rejected. Event batches contain 1–100 observations.
- Request bodies are limited to 64 KiB.
- `Authorization: Bearer <token>` is mandatory. Configure one `COLLECTOR_TENANT_CREDENTIALS` JSON array entry with a stable `tenant_id` and a token of at least 32 characters, for example `[{"tenant_id":"customer-a","token":"<32+ character secret>"}]`. The legacy `COLLECTOR_BEARER_TOKEN` and one-entry `COLLECTOR_TENANT_TOKENS` settings remain supported and map to tenant `legacy`. Startup fails closed if more than one credential is configured.
- A bounded shared queue (256 batches by default) applies immediate backpressure when full. In the tenant-aware router, each distinct tenant also receives a bounded admission share (`ceil((channel capacity + one active worker slot) / distinct tenant count)`); one tenant cannot occupy the entire queue. A permit is released only when its queued batch is dropped after commit/failure, including worker shutdown.
- Authenticated `/metrics` exposes only the caller's tenant counters and its own queue quota/occupancy; it does not expose global queue capacity or other tenants' pending work.
- Optional `Idempotency-Key` values (1–128 visible ASCII characters) make retries safe: the collector stores the key and SHA-256 digest of the exact request bytes in the same DuckDB transaction as the observations.
- Optional retention pruning removes only the configured tenant's old observations and idempotency receipts in one transaction. Configure `COLLECTOR_RETENTION_DAYS`; zero (default) disables pruning.

**HTTP 202 is returned only after the entire batch commits in one DuckDB transaction.** If the queue is full or the database transaction fails, the collector returns 503 instead. A batch is never acknowledged merely because it entered the in-memory queue.

## Durable storage and Parquet

- `COLLECTOR_DATABASE_PATH` selects the DuckDB database; default: `data/collector.duckdb`.
- `COLLECTOR_PARQUET_PATH` selects the Parquet snapshot; default: `data/telemetry.parquet`.
- The database is opened and initialized before the listener accepts traffic. Each batch is inserted in a single transaction; a failed row rolls back the complete batch.
- DuckDB is the recovery source of truth. Its transaction log/database is reopened on restart, so committed batches survive process restarts.
- On graceful shutdown, the worker drains accepted batches and exports a tenant-scoped Parquet snapshot to a sibling temporary file, fsyncs it, and atomically renames it into place.
- An ungraceful termination can leave the Parquet snapshot behind the database. Restart from the DuckDB file and perform a graceful shutdown to regenerate it.
- When `Idempotency-Key` is supplied, the collector stores its key and request-body SHA-256 digest atomically with the batch. Repeating the same key and exact payload returns 202 without inserting observations again; reusing the key with different bytes returns 409. Requests without the header retain at-least-once behavior.
- Idempotency receipts survive a process restart because they are stored in DuckDB. When retention is enabled, receipts are pruned with observations; therefore the configured retention period is also the deduplication guarantee window. Choose a period longer than the maximum client retry horizon.
- `COLLECTOR_RETENTION_DAYS` accepts 0 (disabled) through 36500. When enabled, pruning runs at startup, approximately hourly while batches are being processed, and during graceful shutdown. It deletes old rows and receipts transactionally and issues a DuckDB `CHECKPOINT` to consolidate the write-ahead log. This is not a guaranteed physical database-file shrink; reclaiming free pages requires the offline rebuild described in the "Offline physical compaction" section below.

The token is never logged or stored in plaintext in application state; only its SHA-256 digest is retained and compared in constant time. The configured tenant ID is stable across token rotation and is never accepted from an ingestion request. Event payloads and credentials are never logged. Deploy behind TLS. The default bind address is loopback; configure `COLLECTOR_BIND` explicitly when running behind a trusted TLS-terminating ingress.

## Run

```sh
COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)" cargo run --manifest-path collector/Cargo.toml
```

Liveness: `GET /healthz` (204). Readiness: `GET /readyz` (204). Authenticated process/durable metrics: `GET /metrics`. Retained tenant-scoped trends: `GET /metrics/history?window=24h&bucket=hour&stuck_after_seconds=300`. Correlation drill-down: `GET /v1/operations?correlation_id=<id>&limit=20` (bounded to 50). Ingestion clients may send `X-Correlation-ID` and W3C `traceparent`/`tracestate` headers; valid context is carried through the queue and stored with observations/Parquet exports. Local ingestion: `POST /v1/telemetry/batches`. Remote signed ingestion: `POST /v1/telemetry/signed-batches`.

## Signing-key providers

`COLLECTOR_SIGNING_KEY_PROVIDER` defaults to `static`. The existing `COLLECTOR_SIGNING_KEYS` public-key array remains supported for local/simple deployments.

For external custody, use `vault_transit`:

- `VAULT_ADDR`: Vault address; production requires HTTPS. Plain HTTP is accepted only for loopback development.
- `VAULT_TOKEN`: inject from the deployment secret manager. It is read once at startup, never logged, exported to metrics, or persisted; token renewal/reload is not implemented, so roll the collector before token expiry.
- `COLLECTOR_VAULT_TRANSIT_CONFIG`: versioned JSON object with `schemaVersion: 1`, a Transit `mount`, and key mappings. See [the JSON Schema](../spec/vault-transit-provider-config-v1.schema.json) and [key-provider contract v1](../spec/key-provider-contract-v1.md).

Example (identifiers only; no secrets):

```json
{
  "schemaVersion": 1,
  "mount": "transit",
  "keys": [
    {"keyId":"tenant-a-v1","tenantId":"tenant-a","keyName":"tenant-a-delivery-v1","keyVersion":1,"active":false,"revoked":false},
    {"keyId":"tenant-a-v2","tenantId":"tenant-a","keyName":"tenant-a-delivery-v2","keyVersion":1,"active":true,"revoked":false}
  ]
}
```

The collector needs only Vault key metadata read and Transit verify permissions; it does not need private-key export or Transit sign permission. Producer signers receive only Transit sign permission. Vault key versions support overlap: inactive/non-revoked versions verify, while the single active version signs. Vault `min_encryption_version` blocks old signing versions and `min_decryption_version` revokes old verification versions. The collector's verification path checks Vault metadata for every signed request; producer signing calls the configured Vault sign endpoint directly and relies on Vault's version policy. Vault-side version retirement and provider outages are observed on the next operation. Config-level revocation takes effect after the updated configuration is rolled out.

When `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true`, startup verifies that the configured tenant has an active, usable key; unavailable or invalid key metadata prevents the listener from starting. At runtime, provider unavailable/misconfigured errors return 503 `signing_unavailable`, increment `key_provider_errors_total`, and never admit or persist the batch. Unknown, revoked, cross-tenant, and invalid signatures return 401. No provider failure falls back to unsigned ingestion.

The local seed-backed Ed25519 provider is deterministic for a supplied seed and is intended only for tests/local development. Production keys remain inside Vault/HSM. The CI mock tests require no paid account and do not constitute live production Vault acceptance. See the [rotation, rollback, and recovery runbook](../docs/security/delivery-signing-key-rotation.md).

## Current boundaries

Storage is local to one collector process and filesystem. There is no replication, multi-writer coordination, or distributed rate limiting. The production binary still accepts exactly one tenant credential and one storage volume; shared-process multi-tenant mode remains disabled until queue quotas, administrative paths, recovery, and adversarial isolation tests are complete. Physical database-file compaction is supported only as an offline rebuild, described below. The Rust collector accepts minimized JSON; OTLP/HTTP and OTLP/gRPC are provided by the optional external OpenTelemetry Collector gateway, not natively by the Rust collector. Batch deduplication is opt-in through `Idempotency-Key` and bounded by the configured retention window. Protect and back up the DuckDB file and its containing volume; avoid unsupported network filesystems.
## Single-token deployment boundary

A collector process accepts exactly one stable tenant credential and one local DuckDB volume. Supplying multiple entries through `COLLECTOR_TENANT_CREDENTIALS` or `COLLECTOR_TENANT_TOKENS` fails startup. Existing schema-v1 observations and receipts are migrated transactionally to the explicit `legacy` tenant without dropping records. Schema v2 stores tenant IDs on observations and uses `(tenant_id, idempotency_key)` as the receipt key. Retention and Parquet export APIs filter by tenant. Separate tenants still require separate collector processes, storage volumes, credentials, and ingress authorization until the remaining shared-process isolation gates are complete. Rate-limit state is in memory and resets on process restart.

## Container deployment

The repository root includes a non-root multi-stage `Dockerfile` and hardened `compose.yaml`. The default Compose dashboard is loopback-only and proxies both `/metrics` and `/metrics/history`; terminate TLS at a trusted ingress. The public Caddy profile denies unsigned telemetry and requires producers to use the signed envelope route with `COLLECTOR_SIGNING_KEYS` configured. Keep DuckDB on a supported persistent local volume and back it up. See [the backup, restore, and TLS guide](../docs/backup-restore-tls.md) for SHA-256 verification and non-root restore ownership. Configure `COLLECTOR_RETENTION_DAYS` to set the retention/deduplication window.

## Offline physical compaction

Retention checkpoints the write-ahead log but does not guarantee physical file shrinkage. Stop the collector, take a verified backup, then run the offline rebuild command:

```sh
docker compose stop collector
docker compose run --rm --no-deps --entrypoint /usr/local/bin/compact collector /data/collector.duckdb
docker compose start collector
```

The command rebuilds the database in a sibling file and atomically replaces the original. Do not run it while any process has the database open.

## OTLP JSON adapter

`integration/otlp-json-adapter.mjs` accepts OTLP JSON Logs at `POST /v1/logs` and maps only the explicit `resilient.route_index`, `resilient.outcome`, `resilient.duration_ms`, and optional `http.response.status_code` attributes. Log bodies, resource attributes, and unrelated fields are discarded. The adapter itself handles OTLP/JSON Logs, not protobuf/gRPC, and does not synthesize idempotency keys; upstream retries remain at-least-once. For OTLP/HTTP and OTLP/gRPC, use the optional external OpenTelemetry Collector gateway in the Compose profile, described in [the protocol expansion](../docs/protocol-expansion.md). The pure converter has Node tests for mapping, bounds, and privacy minimization. Configure `COLLECTOR_URL`, `COLLECTOR_BEARER_TOKEN`, and optionally `OTLP_ADAPTER_PORT`.
