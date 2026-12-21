# Observability, benchmark, and fault-injection lab

## Authenticated collector metrics

The collector exposes \`GET /metrics\` as bearer-authenticated JSON. It reports ingestion request totals, committed batches/events, idempotent duplicates, authentication and validation failures, rate limiting, queue rejections, storage failures, idempotency conflicts, and current queue capacity/availability.

## Tenant-scoped operation receipt lookup

The collector also exposes GET /v1/operations/{operation_id} on the collector listener. It requires a configured bearer credential and resolves tenant identity from that credential; the operation ID is only a lookup key and never selects a tenant. The response is the latest accepted revision of the v1 operation receipt for that tenant. A missing operation and an operation owned by another tenant both return the same 404 not_found response.

Receipt revisions are persisted in DuckDB and survive collector restart. The internal storage append API validates the v1 schema, immutable operation identity, monotonic revisions, lifecycle transitions, attempt/retry counters, and duplicate/conflicting updates. There is deliberately no public receipt-write, replay, acknowledge, enumerate, administrative, deletion, or audit-query route. Receipt history is retained using the collector's tenant-scoped retention window, measured from server-recorded receipt time.

The lookup returns only contract fields such as stable IDs, destination reference, lifecycle status/timestamps, attempt/retry counters, correlation ID, traceparent/tracestate, and normalized failure category/code. It never returns bearer tokens, raw payloads, full destination URLs, IP addresses, or arbitrary request headers. The dashboard sidecar proxies `/metrics*`; the read-only dashboard displays durable trend lines and failure-category aggregates. The dashboard also provides authenticated operation-ID lookup and bounded correlation-ID search (20 results by default, 50 maximum), scoped to the bearer token's tenant.


The default Docker Compose stack serves \`dashboard/index.html\` at \`http://127.0.0.1:8081\` through a loopback-only Caddy sidecar. The sidecar serves the static page and proxies the same-origin \`/metrics\` path to the collector, so the browser does not need permissive CORS. The collector's own port remains loopback-only at \`http://127.0.0.1:8080\`. Enter the bearer token in the dashboard; it is held only in page memory and is not written to local storage. Both host ports are loopback-only by default. Do not expose the metrics endpoint publicly without TLS and access controls.

## Repeatable benchmark

Run against a dedicated, otherwise idle collector with a test-only token:

\`\`\`sh
COLLECTOR_BEARER_TOKEN="$COLLECTOR_BEARER_TOKEN" COLLECTOR_DATABASE_PATH=/path/to/collector.duckdb node scripts/benchmark-collector.mjs --url=http://127.0.0.1:8080/v1/telemetry/batches --pid="$(pgrep -f resilient-delivery-collector | head -n 1)" --requests=30 --concurrency=4 --warmup=10 --trials=5 --pause-ms=15000
\`\`\`

Each trial runs sequentially with fresh idempotency keys. Optional warm-up requests run before measurement and are reported separately, not included in measured throughput. The default 15-second pause between trials allows the default burst-30 token bucket to refill at 2 requests/second; override it with `--pause-ms` only when the rate-limit configuration justifies doing so. The output includes aggregate and per-trial p50/p95/p99 latency, attempted request rate, HTTP status distribution, and committed batches/events per second. **Only HTTP 202 counts as committed throughput**: the collector contract guarantees the batch transaction has committed before returning 202. 409, 429, 503, and transport errors remain visible but do not inflate successful throughput. Every benchmark request contains exactly one event.

The collector's default rate limiter (burst 30, refill 2 requests/second) materially affects results; the benchmark does not bypass it. Choose request counts and concurrency that intentionally exercise the configured limit, and report rate-limited results as such rather than calling attempted requests/sec capacity. Run the benchmark on a quiet host; record hardware/VM size, CPU/memory limits, OS/kernel, container digest, Rust build mode, DuckDB storage path, rate-limit configuration, request count, concurrency, warm-up, and trial duration. The benchmark now captures authenticated `/metrics` snapshots before and after each trial, process CPU/RSS with `--pid` or Docker CPU/memory/image data with `--container`, and DuckDB file size/growth using `COLLECTOR_DATABASE_PATH` or `--database-path`. It records queue capacity/availability/rejections and counter deltas in each trial receipt. The host/container CPU and memory values are point-in-time samples, not continuous profiling; unavailable metric sources fail explicitly rather than becoming zero. Receipts deliberately replace the configured database path with `local-filesystem-path-redacted`; missing-file errors also omit the path. Never include the bearer token in a saved receipt.

Workstation runs are engineering baselines only. They do not establish production SLOs or target capacity. Agree expected-load and overload profiles, run repeated trials on the actual target host, and retain the raw JSON output before making a release decision.

## Fault injection proxy

For local development only:

\`\`\`sh
node scripts/fault-proxy.mjs --target=http://127.0.0.1:8080 --port=9080 --delayMs=150 --failEvery=5 --status=503
\`\`\`

The proxy can add fixed latency, return a chosen status every Nth request, or drop every Nth connection. Point a local test client at the proxy. It binds only to loopback and does not log request bodies or authorization values. Do not use it as a production proxy.

## Limits

Ingestion counters and queue occupancy are process-local and reset when the collector restarts. Durable lifecycle metrics and time-series buckets are derived from DuckDB receipt revisions. The history API caps queries at 30 days; `COLLECTOR_RETENTION_DAYS` controls physical history retention, and its default `0` disables pruning, so operators must configure a nonzero value to bound database growth. The history endpoint returns aggregate buckets and normalized failure categories only—never operation IDs or payloads—and is tenant-scoped by the authenticated bearer token. These metrics and trace fields are not a durable audit log or distributed tracing backend; trace propagation through a separate delivery worker remains dependent on the worker lifecycle tracked by #247. The dashboard is read-only and now shows trends/backlog signals plus operation/correlation drill-down. End-to-end W3C trace propagation through worker handoffs and multi-tenant administrative views remain open.
