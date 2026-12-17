# Backup, Restore, and TLS Deployment

## Backup and restore

DuckDB is the durable recovery source of truth. Stop the collector cleanly before copying the database so no writer or WAL activity is in progress. The backup command copies to a temporary sibling, fsyncs, atomically renames, and writes a SHA-256 sidecar:

```sh
node scripts/backup-restore.mjs backup /data/collector.duckdb /backups/collector.duckdb
node scripts/backup-restore.mjs restore /backups/collector.duckdb /data/collector.duckdb
```

Restore verifies the sidecar digest before changing the destination. Always restore into an isolated path first and start the collector against that path for verification. These scripts intentionally do not copy a live database; do not run them while the collector is writing.

### Back up the Compose named volume

The default Compose deployment stores the database in the named `collector-data` volume, not in a host `./data` directory. Stop the writer, use its stopped container as the volume source, and copy the verified backup and sidecar out of a short-lived Node helper container:

```sh
mkdir -p backups
docker compose stop collector
collector_id="$(docker compose ps --all --quiet collector)"
test -n "$collector_id"
docker run --name resilient-delivery-backup --volumes-from "$collector_id" \
  -v "$PWD/scripts:/scripts:ro" node:22-alpine \
  node /scripts/backup-restore.mjs backup /data/collector.duckdb /tmp/collector.duckdb
docker cp resilient-delivery-backup:/tmp/collector.duckdb "$PWD/backups/collector.duckdb"
docker cp resilient-delivery-backup:/tmp/collector.duckdb.sha256 "$PWD/backups/collector.duckdb.sha256"
docker rm resilient-delivery-backup
docker compose start collector
```

The host receives files through `docker cp`, so the backup is owned by the invoking user. Keep the backup directory outside version control and protect it as sensitive operational data.

A DuckDB backup is a whole-database artifact. If the database contains multiple tenant namespaces, the backup contains all of them; protect and restore it as a whole. This release has no per-tenant backup, selective restore, or tenant-deletion API. Backup and restore are privileged operator-level filesystem operations, not tenant-facing actions. Batch receipts are tenant-scoped idempotency evidence, not an immutable security audit log; receipts are removed by the same tenant-scoped retention operation as expired observations. This release exposes no tenant-facing audit-query or administrative API.

To rehearse a restore into a fresh disposable volume, initialize its ownership before restoring as the collector's non-root identity:

```sh
docker volume create resilient-delivery-restore
docker run --rm --user 0:0 -v resilient-delivery-restore:/data alpine:3.20 chown 10001:10001 /data
docker run --rm --user 10001:10001 \
  -v resilient-delivery-restore:/data \
  -v "$PWD/backups:/backups:ro" \
  -v "$PWD/scripts:/scripts:ro" node:22-alpine \
  node /scripts/backup-restore.mjs restore /backups/collector.duckdb /data/collector.duckdb
```

Start a disposable collector against that volume and verify readiness, a known replay (202), and a conflicting payload (409) before deleting the test container and volume. Never point a restore rehearsal at the only production volume.

After restoring DuckDB, regenerate the derived Parquet snapshot before starting the collector. DuckDB is the recovery source of truth; an existing `telemetry.parquet` may describe a different volume state. The offline utility writes a sibling candidate, verifies its row count against DuckDB, and only then atomically replaces the destination. Run it as the collector's UID/GID `10001:10001`.

A complete disposable verification example (after creating the restore volume above) is:

```sh
docker compose build collector
cleanup() {
  docker rm -f resilient-restore-check >/dev/null 2>&1 || true
  docker volume rm resilient-delivery-restore >/dev/null 2>&1 || true
}
trap cleanup EXIT
docker run --rm --user 10001:10001 \
  -v resilient-delivery-restore:/data \
  --entrypoint /usr/local/bin/export-parquet \
  resilient-delivery-collector:local \
  /data/collector.duckdb /data/telemetry.parquet
docker run -d --name resilient-restore-check \
  -e COLLECTOR_BIND=0.0.0.0:8080 \
  -e COLLECTOR_BEARER_TOKEN="$COLLECTOR_BEARER_TOKEN" \
  -e COLLECTOR_DATABASE_PATH=/data/collector.duckdb \
  -v resilient-delivery-restore:/data \
  -p 127.0.0.1:18082:8080 resilient-delivery-collector:local
ready=false
for attempt in $(seq 1 60); do
  if curl --fail --silent http://127.0.0.1:18082/readyz >/dev/null; then
    ready=true
    break
  fi
  sleep 1
done
test "$ready" = true
payload='{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":1,"outcome":"success","durationMs":1,"status":200}]}'
post() {
  curl --silent --output /dev/null --write-out '%{http_code}' \
    -H "Authorization: Bearer $COLLECTOR_BEARER_TOKEN" \
    -H 'Content-Type: application/json' -H 'Idempotency-Key: restore-check' \
    --data "$1" http://127.0.0.1:18082/v1/telemetry/batches
}
test "$(post "$payload")" = 202
test "$(post "$payload")" = 202
conflicting_payload='{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":1,"outcome":"success","durationMs":2,"status":200}]}'
test "$(post "$conflicting_payload")" = 409
```

The two health endpoints return HTTP 204. The three ingestion assertions require `202`, `202`, and `409` respectively. The cleanup trap removes only the disposable test container and restore volume. If the collector image is not tagged locally as shown, use the exact image tag produced by the Compose build.

## Physical compaction

Retention deletes expired rows and checkpoints the WAL, but a checkpoint alone does not guarantee that the DuckDB file shrinks. To reclaim free pages, stop the collector and run the offline rebuild utility against the persistent volume:

```sh
docker compose stop collector
docker compose run --rm --no-deps --entrypoint /usr/local/bin/compact collector /data/collector.duckdb
docker compose start collector
```

The compaction command copies the complete DuckDB database into a fresh sibling file, fsyncs it, and atomically replaces the original. Never run it while the collector or another process has the database open. Take a verified backup first.

## TLS ingress

The optional Caddy profile terminates HTTPS and proxies to the collector over the private Compose network. Set `COLLECTOR_DOMAIN` to a DNS name pointing at the host, then run:

```sh
export COLLECTOR_DOMAIN=telemetry.example.com
: "${COLLECTOR_BEARER_TOKEN:?load the token from the approved secret manager first}"
# Optional host-side mappings; Caddy continues to listen on 80/443 inside Compose.
export COLLECTOR_TLS_HTTP_HOST_PORT=80
export COLLECTOR_TLS_HTTPS_HOST_PORT=443
docker compose --profile tls up -d
```

The host-side TLS mappings default to 80/TCP and 443/TCP+UDP. Override them when those host ports are occupied or when a local/NAT setup requires alternate host ports; the container-side Caddy listeners remain 80/443. For public ACME validation, the public ports 80 and 443 must still reach the configured host-side mappings. Caddy obtains and renews certificates automatically. Load the bearer token into the environment from the approved secret manager before running the command; do not type a literal secret into shell history. Keep ports 80/443 reachable for ACME validation. The collector's direct host port remains loopback-only; public traffic should enter through Caddy. For environments with an external ingress, do not enable the Caddy profile and configure the ingress to forward to the private collector service.

## Upgrade and schema migration

Use immutable image tags, back up the database before upgrade, deploy the new image, verify `/healthz` and `/readyz`, and run a small authenticated test batch. Keep the previous image and verified backup available for rollback.

The collector records applied DuckDB schema versions in `collector_schema_migrations`. Schema version 1 is additive: opening a legacy database that already contains `observations` but predates idempotency receipts creates `batch_receipts` and records version 1 without rewriting or deleting observations. A database with a schema version newer than the binary supports is rejected at startup (fail-closed). The migration is covered by `migrates_legacy_database_without_losing_observations`, which opens a real legacy DuckDB file, verifies the old row remains, and writes a receipt using the upgraded schema.

Future non-additive migrations must be versioned, backup-first, tested against a copy of production data, and accompanied by a rollback/restore drill before deployment. Do not downgrade a database after a migration unless the previous binary explicitly supports that schema version.

## Authentication and storage boundary

The production collector executable accepts exactly one bearer token for its one local DuckDB storage volume. Supplying multiple tokens through `COLLECTOR_TENANT_TOKENS` is rejected at startup (fail-closed). The router and storage library support tenant-scoped multi-tenant behavior in integration tests, but this is not production shared-process multi-tenancy. Until the separate production acceptance matrix is complete, deploy one collector process and one storage volume per tenant, with independently managed credentials and ingress authorization. Do not treat independent token rate limits or idempotency namespaces as tenant isolation.


## Restored database ownership

The production collector runs as UID/GID `10001:10001`. When restoring a database into a bind mount or named volume, run the restore operation as that same identity (or explicitly set ownership to `10001:10001`) so the non-root collector can open the restored file. Do not solve this by running the collector as root or by making the data directory world-writable. Verify the restored database by starting the collector and checking readiness plus a known idempotency receipt before returning traffic.


## Local secret generation and rotation

Generate a token outside the repository and keep it in a user-owned, mode-0600 file or an approved secret manager:

```sh
install -d -m 0700 "$HOME/.config/resilient-delivery"
umask 077
openssl rand -hex 32 > "$HOME/.config/resilient-delivery/collector.token"
chmod 0600 "$HOME/.config/resilient-delivery/collector.token"
export COLLECTOR_BEARER_TOKEN="$(cat "$HOME/.config/resilient-delivery/collector.token")"
```

Do not commit the token file, put the token literal in shell history, print it, or attach it to evidence. Compose reads `COLLECTOR_BEARER_TOKEN` from the process environment. Keep the token out of `.env` files tracked by Git.

The collector deliberately accepts one token only; there is no dual-token overlap window. Plan rotation as a short maintenance cutover:

1. Pause senders and allow in-flight batches to finish; retain their idempotency keys for reconciliation.
2. Generate a new token and update the approved secret store and client configuration.
3. Stop the collector cleanly, load the new token into `COLLECTOR_BEARER_TOKEN`, and recreate the collector.
4. Verify readiness and one authenticated test batch, then resume senders. The old token must be rejected.
5. Record the rotation time without recording either token.

Idempotency receipts are scoped to the stable server-configured tenant ID and idempotency key, not to the bearer-token digest. Rotating a credential while preserving its tenant mapping therefore preserves the idempotency namespace. Keep the tenant mapping stable through credential rotation and retain the retry horizon; changing the tenant ID intentionally creates a separate namespace.

## Local resource and retention controls

The Compose defaults are intentionally conservative: 64 KiB maximum request body, 100 events per batch, a bounded 256-batch queue, rate-limit burst 30 and refill 2 requests/second, and retention disabled (`COLLECTOR_RETENTION_DAYS=0`). Configure `COLLECTOR_RATE_CAPACITY`, `COLLECTOR_RATE_PER_SECOND`, and `COLLECTOR_RETENTION_DAYS` for the workload; retention also bounds the idempotency-receipt window. Choose a retention period longer than the maximum client retry horizon.

There is no universal CPU, memory, or throughput guarantee. Measure the actual host with `docker stats`, monitor the persistent volume and database growth, and use the three-trial benchmark receipt for workstation engineering evidence only. Do not turn a local measurement into a production SLO or capacity promise.

## Troubleshooting

Start with service state and bounded logs:

```sh
docker compose ps --all
docker compose logs --no-color --tail 100 collector dashboard
curl --fail --silent --output /dev/null --write-out '%{http_code}\\n' http://127.0.0.1:${COLLECTOR_HOST_PORT:-8080}/healthz
curl --fail --silent --output /dev/null --write-out '%{http_code}\\n' http://127.0.0.1:${COLLECTOR_HOST_PORT:-8080}/readyz
```

Both health endpoints return HTTP 204 when healthy/ready. A 503 from ingestion indicates bounded-queue or storage backpressure; do not retry indefinitely without backoff. A 401 indicates a missing or mismatched bearer token. A 409 indicates an idempotency key was reused with different request bytes. Inspect container exit state and disk availability before restarting repeatedly. Never paste unredacted environment output, bearer headers, request bodies, or raw diagnostic bundles into an issue.

The dashboard is loopback-only by default at `http://127.0.0.1:${DASHBOARD_HOST_PORT:-8081}`; its `/metrics` proxy still requires the collector bearer token. Do not expose the development dashboard or direct collector HTTP port to a LAN or the public internet.

## Upgrade and rollback procedure

Before an upgrade:

1. Record the source commit and current collector image ID; preserve the previous image under a distinct local tag.
2. Stop the collector cleanly and take a verified SHA-256 backup.
3. Build or pull the candidate image by immutable digest where available; do not rely on a mutable `latest` tag for rollback.
4. Start the candidate and verify `/healthz`, `/readyz`, authenticated ingestion, idempotency replay, and conflict rejection.
5. Retain the previous image and backup until the candidate has passed the agreed observation period.

If the candidate fails, stop it, restore the verified backup into the collector volume as UID/GID `10001:10001`, restore the previous image tag, and start the previous binary. Verify readiness and a small authenticated test batch before resuming senders. A rollback is valid only if the previous binary supports the restored database schema; a binary must fail closed rather than open a newer unsupported schema. Keep the original backup unchanged until rollback is accepted.

## Uninstall and data-preserving cleanup

To stop and remove the local containers and network while preserving persistent data:

```sh
docker compose down
```

This does not remove the named collector and Caddy volumes. Before permanently deleting data, create and verify an independent backup and confirm that the operator explicitly intends to discard the local history. Only then:

```sh
docker compose down --volumes --remove-orphans
```

The `--volumes` option destroys the Compose-managed DuckDB, Caddy data, and Caddy configuration volumes. Do not use it as a routine restart or troubleshooting command.
