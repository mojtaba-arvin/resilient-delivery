# Protocol and SDK Expansion

## OTLP Protobuf and gRPC

The optional OpenTelemetry Collector Contrib bridge is the protocol boundary:
- OTLP/gRPC is accepted on loopback port 4317.
- OTLP/HTTP (including protobuf payloads) is accepted on loopback port 4318.
- The collector normalizes and exports OTLP HTTP/JSON to the existing minimized adapter.
- The adapter forwards only the allowlisted `resilient.route_index`, `resilient.duration_ms`, `resilient.outcome`, and optional HTTP status attributes.

This avoids claiming that the Rust collector itself implements the OTLP protobuf wire protocol. It is an interoperable gateway deployment, with an explicit translation boundary.

Start with `docker compose --profile otlp up --build`. Configure an OTLP SDK exporter to `http://127.0.0.1:4317` (gRPC) or `http://127.0.0.1:4318` (HTTP). The adapter requires `COLLECTOR_BEARER_TOKEN`.

## Node.js SDK

`sdk-node/index.mjs` exports `createResilientClient`. It uses only Node's Fetch API, restricts requests to application-owner-configured HTTPS origins in production, blocks redirects, enforces deadlines, and retries only safe methods or requests carrying an Idempotency-Key. It intentionally does not persist credentials or infer additional origins.

## Go SDK

The source module in `sdk-go/` provides a standard-library-only HTTP client with caller `context.Context` cancellation, per-attempt deadlines, configured-origin failover, idempotency-aware retries, and redirect refusal. Its opt-in observation queue is bounded by item count and age, stores only the minimized telemetry v1 shape, and performs no automatic delivery. Go 1.26.x and 1.27.x are the CI compatibility targets. Implementation is tracked in Issue #173; module publication remains separate.

## Compatibility contract

The browser, Node, Python, and Go SDKs share the finite origin allowlist, minimized telemetry schema, and idempotency requirements. OTLP translation is deliberately minimized; arbitrary log bodies, resource attributes, and customer identifiers are not forwarded.
