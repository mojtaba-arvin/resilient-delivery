# Resilient Delivery

SDK implementation, cross-SDK conformance, and publication states are tracked separately in [the SDK status matrix](docs/sdk-status.md) and [the roadmap](docs/roadmap.md).

A privacy-first delivery SDK for applications that need reliable requests across explicitly configured origins.

**Status: early development; local/self-hosted acceptance is in progress.** The repository includes a TypeScript Web SDK, bounded IndexedDB offline queue, Ed25519 policy verification and publisher, a Rust/Axum collector with transactional DuckDB storage, read-only metrics dashboard, benchmark and network-fault tooling, a Node.js SDK, and an optional OpenTelemetry Collector gateway. OTLP protobuf/gRPC is gateway-based, not native Rust collector support. A local/self-hosted release requires exact-SHA CI, reproducible workstation builds, Docker Compose smoke/recovery, tenant-isolation and backup/restore evidence, and a three-trial workstation benchmark. Internet-facing production deployment is a separate optional profile that additionally requires real DNS/TLS, independent backup storage, target-hardware capacity validation, runtime security review, and operational ownership.

## Principles

- Routing decisions happen locally; no control-plane round trip is required.
- Only origins explicitly configured by the application owner are eligible.
- No IP address, persistent device identifier, request body, or full URL is collected.
- Telemetry is opt-in. Without consent, local routing still works.
- Non-idempotent requests are never retried unless an idempotency key is supplied and enforced by the server.
- No VPN, traffic obfuscation, covert transport, proxy discovery, or circumvention features.

## Web SDK

Runtime: TypeScript and browser Fetch API; no runtime dependencies.

```ts
import { ResilientClient } from "@resilient-delivery/web";
const client = new ResilientClient({
  primaryOrigin: "https://api.example.com",
  fallbackOrigins: ["https://api-backup.example.com"],
});
const response = await client.fetch("/v1/catalog");
```

For non-idempotent operations, pass an application-generated key that the server enforces:

```ts
await client.fetch("/v1/orders", {
  method: "POST",
  headers: { "Idempotency-Key": orderAttemptId },
  body: JSON.stringify(order),
});
```

## Rust collector

The Axum service accepts local/legacy versioned batches at `POST /v1/telemetry/batches` and authenticated Ed25519 envelopes at `POST /v1/telemetry/signed-batches`. The signed route verifies the tenant-bound signature before rate-limit admission, queue admission, or persistence. It rejects unknown/revoked keys, cross-tenant use, tampering, invalid signatures, unknown fields, and oversized batches. Set `COLLECTOR_REQUIRE_SIGNED_ENVELOPES=true` to disable the unsigned route for direct deployments.

**HTTP 202 is returned only after the complete batch commits in DuckDB.** The DuckDB file is the recovery source of truth. On graceful shutdown, the collector drains the queue and writes an fsynced Parquet snapshot using a temporary file and atomic rename. An abrupt stop can leave the Parquet snapshot stale, but committed DuckDB transactions are used for restart recovery. The protocol is at-least-once by default. When the client supplies `Idempotency-Key`, the collector stores a tenant-scoped key and payload digest in the same DuckDB transaction; unsigned requests use the exact request-body digest, while signed requests use the canonical payload digest (independent of signing-key rotation). Replaying the same key and payload returns 202 without a second insert, while reusing the key with different payload bytes returns 409. This deduplication is bounded by the configured retention window. Requests without the header can create duplicates after an ambiguous network outcome. See [collector/README.md](collector/README.md) for environment variables, delivery semantics, and operational boundaries.

For remote ingress, use the optional TLS Caddy profile and configure verification through `COLLECTOR_SIGNING_KEYS` (static public-key mode) or the versioned Vault Transit provider (`COLLECTOR_SIGNING_KEY_PROVIDER=vault_transit`, `VAULT_ADDR`, `VAULT_TOKEN`, and `COLLECTOR_VAULT_TRANSIT_CONFIG`). The public Caddy profile denies unsigned `/v1/telemetry/batches`; remote producers must use `/v1/telemetry/signed-batches`. Public keys are not secrets; producer private keys must remain in the producer's secret store and must never be committed or logged. The default loopback host port and internal Compose network retain unsigned ingestion for local development. See [Signed Delivery Envelope v1](spec/delivery-envelope-v1.md), the [key-provider contract v1](spec/key-provider-contract-v1.md), and the [signing-key rotation runbook](docs/security/delivery-signing-key-rotation.md).

The default Compose stack also serves the read-only dashboard at `http://127.0.0.1:8081`; enter the bearer token in the page to view authenticated metrics, retained delivery trends, and tenant-scoped operation/correlation drill-down through a same-origin proxy. SDK-supplied correlation IDs and W3C trace context are retained through collector ingestion and durable exports. The dashboard and collector ports bind to loopback only. The owner-workstation evidence rehearsal uses the digest-locked Linux runner described below (Stages 0, 1, and 3). The scripts in a clean checkout remain available for individual developer diagnostics; hosted CI and local Compose smoke results are not owner-hardware acceptance.

## Run locally with Docker Compose

Requirements: Docker Engine with the Compose plugin, and OpenSSL (or another secure way to generate a random token). No cloud account, public domain, or paid service is required.

From a clean checkout:

```sh
export COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"
docker compose up --build -d
docker compose ps
curl --fail --silent --show-error http://127.0.0.1:8080/healthz
curl --fail --silent --show-error http://127.0.0.1:8080/readyz
curl --fail --silent --show-error \
  -H "Authorization: Bearer ${COLLECTOR_BEARER_TOKEN}" \
  http://127.0.0.1:8080/metrics
```

Send a minimized test batch (HTTP 202 means the batch committed):

```sh
curl --silent --show-error --output /dev/null --write-out 'HTTP %{http_code}\n' \
  -H "Authorization: Bearer ${COLLECTOR_BEARER_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Idempotency-Key: local-quickstart-1' \
  --data '{"schemaVersion":1,"events":[{"schemaVersion":1,"routeIndex":0,"outcome":"success","durationMs":12,"status":200}]}' \
  http://127.0.0.1:8080/v1/telemetry/batches
```

Follow logs with `docker compose logs -f collector`. Stop with `docker compose down` when finished.

The Compose profile publishes the collector on **127.0.0.1 only**. This is a local-development endpoint, not an internet-facing deployment. Keep the generated token in your shell environment; do not commit it or paste it into logs/issues. The named `collector-data` volume persists across container recreation.

To stop the service while preserving data:

```sh
docker compose down
```

To remove the containers **and permanently delete the local database volume** (destructive):

```sh
docker compose down --volumes
```

For ingestion examples, backup/restore, optional TLS ingress, and the one-process/one-volume/one-credential tenant boundary, see [collector operations](collector/README.md) and [Backup, Restore, and TLS Deployment](docs/backup-restore-tls.md). Do not expose port 8080 directly to a LAN or the internet; use the documented TLS/reverse-proxy profile and its operator prerequisites.

## Linux workstation evidence runner

The owner-acceptance runner is a prebuilt Linux image in the private GHCR package. It is published from protected `main` with a digest, BuildKit SBOM, signed provenance, and a checksummed **draft image-lock release**. The image lock binds the exact source SHA, image digest, build run/attempt, and RustSec advisory database snapshot.

**Use only the digest in `image.reference` from the image-lock file. Do not use `:latest`, `:sha-<commit>`, or another mutable tag.**

1. In GitHub Releases → Drafts, open the latest matching `workstation-image-lock-*` release.
2. Download `workstation-image-lock.json` and `workstation-image-lock.json.sha256`; verify the checksum with `sha256sum -c workstation-image-lock.json.sha256`.
3. Read `source.sha` and `image.reference` from the verified JSON.
4. On the designated Linux workstation, fetch the launcher from that exact source commit and run it with the digest:

```bash
export SOURCE_SHA='FULL_40_CHARACTER_SOURCE_SHA_FROM_LOCK'
export IMAGE_REF='ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:IMAGE_DIGEST_FROM_LOCK'
export WORKSTATION_EXPECTED_SOURCE_COMMIT="$SOURCE_SHA"
curl -fsSL "https://raw.githubusercontent.com/mojtaba-arvin/resilient-delivery/$SOURCE_SHA/scripts/workstation-readiness.sh" \
  -o /tmp/workstation-readiness.sh
bash /tmp/workstation-readiness.sh "$IMAGE_REF"
```

The host needs Linux (amd64 or arm64), Bash, curl, Docker Engine, and access to `/var/run/docker.sock`. It does not need a repository clone, Node, pnpm, Rust/Cargo, Git, GitHub CLI, Compose, or a host package manager. If `GH_TOKEN` is not set, the launcher prompts for it without echoing the value. Use a classic GitHub PAT with `public_repo` (or `repo`) and `read:packages`; these permissions allow the private GHCR pull, draft evidence release, and Issue #31 comment. Never put the token in command-line arguments, files, receipts, or shell tracing.

The launcher verifies the digest-pinned image and its source/build labels, then executes Stages 0, 1, and 3. It uploads sanitized receipts and checksums to a uniquely tagged **draft evidence prerelease** and comments on Issue #31. This is owner-workstation evidence, not a product release or production deployment. The GitHub-hosted image preflight and final-image CI are engineering regression evidence only; they do not replace the owner run. The Docker socket grants control over the host Docker daemon, so run only the trusted project image. See [the zero-infrastructure runbook](docs/zero-infrastructure-release-path.md).


## Development

Requirements: Node.js 22+, pnpm 9+; Rust stable for the collector.

```sh
pnpm install --frozen-lockfile
pnpm typecheck
pnpm test
pnpm build
cargo fmt --manifest-path collector/Cargo.toml -- --check
cargo clippy --manifest-path collector/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path collector/Cargo.toml
cargo build --release --manifest-path collector/Cargo.toml
```

## Offline browser delivery

The optional `IndexedDBOfflineQueue` stores bounded, age-limited application payloads in IndexedDB. It removes a payload only after the application's authenticated sender confirms success. The sender receives the stable queue item ID as its second argument; forward it as the collector's `Idempotency-Key` header so a crash after server commit but before local deletion does not create duplicate observations. The queue defaults to its own `resilient-delivery-offline` IndexedDB database (separate from the policy-version database); configure a stable database name, maximum item count, maximum age, and per-payload byte limit. The optional Service Worker asset (`sdk-web/public/resilient-delivery-sw.js`) uses Background Sync only as a best-effort wake-up signal; it never stores credentials or sends network requests itself. The page handles the message and flushes with the application's authenticated sender. If Background Sync is unavailable, `installOnlineFlushHandler(queue, sender)` flushes on page startup and the browser's `online` event. The Service Worker wake-up handler and online fallback share the queue's per-instance flush lock. **This is not guaranteed background delivery:** browser support and scheduling vary, browsers/operating systems may throttle or suppress background events, and a fully closed browser cannot be relied on to wake and upload queued data. Delivery resumes only when the browser runs the page or an eligible background event is actually dispatched. IndexedDB can also be evicted or cleared by the user/browser.

Queue delivery is at-least-once across process crashes: a crash after server acceptance but before local deletion can cause a replay. Use collector `Idempotency-Key` support where available. Multiple tabs/queue instances should be coordinated by the application; this initial queue serializes flushes per instance only. Enqueue only consented, minimized observations.

## Observability and performance lab

See [docs/observability-and-lab.md](docs/observability-and-lab.md) for authenticated collector metrics and retained history, the dashboard, benchmark runner, and local fault-injection proxy.

## Deployment and integration

A non-root Docker image and hardened Compose stack are provided at the repository root. Each collector process accepts exactly one bearer token for its local DuckDB volume; multiple tokens on shared storage fail startup and do not provide tenant isolation. See [collector/README.md](collector/README.md) for liveness/readiness, persistent storage, backup/restore, and the OTLP JSON Logs adapter. Deploy behind a trusted TLS-terminating ingress; the Compose port is loopback-only by default. An optional OpenTelemetry Collector Contrib gateway accepts OTLP/HTTP and OTLP/gRPC and translates minimized logs to the JSON adapter; the Rust collector itself does not natively accept protobuf/gRPC.

## Policy publishing and distribution

See [docs/policy-publishing.md](docs/policy-publishing.md) for the Ed25519 signing CLI, immutable version artifacts, monotonic publication, static hosting, and key rotation.

## Signed policy verification

The SDK exports `verifyPolicyBundle` for owner-signed Ed25519 bundles. Configure the public-key ring and the immutable application-owned origin allowlist. Use `IndexedDBPolicyVersionStore` to persist the highest accepted policy version across page reloads:

```ts
import { IndexedDBPolicyVersionStore, verifyPolicyBundle } from "@resilient-delivery/web";

const versionStore = new IndexedDBPolicyVersionStore({
  databaseName: "my-application",
});
const policy = await verifyPolicyBundle(bundle, {
  publicKeys,
  allowedOrigins: ["https://api.example.com", "https://backup.example.com"],
  versionStore,
});
// On application shutdown, close the connection if appropriate:
await versionStore.close();
```

The adapter reads and conditionally advances the version in one IndexedDB `readwrite` transaction and resolves only after the transaction commits. IndexedDB serializes overlapping readwrite transactions on the same object store, preventing concurrent callers from accepting stale versions. If IndexedDB is unavailable, blocked, or fails, verification fails closed. The application should keep the database name stable and avoid deleting or clearing this store; storage eviction or user-cleared site data cannot be prevented by a browser SDK.

## Roadmap

1. Phase 0: contracts, privacy/security constraints, SDK API, CI.
2. Phase 1: adaptive route selection, safe failover, bounded local telemetry, per-attempt deadlines, cancellation, redirect containment, and signed-policy verification.
3. Phase 2: durable collector storage, policy publishing service, and collector operations hardening.
4. Phase 3: network lab, fault injection, and dashboard.
5. Phase 4: operational readiness and a verified stable release, including target deployment, TLS, tenant isolation, independent backup/restore, capacity validation, security review, and rollback evidence.
6. Android and iOS SDKs are deferred until the core service has completed its operational-readiness gate; they are not on the current critical path.

See [the release-readiness checklist](docs/release-readiness.md) before any production deployment or release. The [zero-infrastructure release path](docs/zero-infrastructure-release-path.md) describes the no-spend work that can be completed before provisioning a target environment. Also see [GOVERNANCE.md](GOVERNANCE.md), [SECURITY.md](SECURITY.md), and [docs/architecture.md](docs/architecture.md).




## Data enablement roadmap

This repository's BYOD, self-hosted data intake, qualification, provenance, and evaluation decisions are recorded in the [data enablement adoption roadmap](docs/data-enablement-roadmap.md). The shared architecture principles are maintained in [commands](https://github.com/mojtaba-arvin/commands/blob/main/docs/data-enablement-architecture.md); implementation remains repository-owned.
