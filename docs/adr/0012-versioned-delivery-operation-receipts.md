# ADR 0012: Versioned delivery operation receipts

- Status: Accepted
- Date: 2026-12-17
- Issue: #243

## Context

The collector's HTTP 202 response acknowledges a committed telemetry batch, and its optional idempotency receipt prevents duplicate telemetry insertion. Neither represents the lifecycle of a generic delivery operation. Consumers need a portable operation identifier and an explicit distinction between queue admission, transport acceptance, destination delivery, and application processing.

The shared capability must work across Web, Node.js, Python, and Go without introducing payload capture or a shared database requirement. Future tenant isolation and durable queue work must be able to scope receipts by tenant and operation.

## Decision

Define a language-neutral JSON Schema v1 receipt with a stable operation ID, opaque tenant/producer/consumer/destination references, revision, lifecycle status, timestamps, attempt/retry counters, optional correlation/trace context, and normalized failure category/code.

Use six states: queued, attempted, accepted, delivered, failed, and expired. Delivered, failed, and expired are terminal. Accepted means the destination transport accepted the operation; it does not mean the consumer processed it. Every state change increments a revision. Exact duplicate revisions are idempotent, stale revisions are ignored, same-revision conflicts and illegal transitions are rejected.

Keep receipts privacy-minimized: no payload, credentials, full URL, IP address, stable device identifier, or free-form exception text. Receipt lookup and mutation must be authorized and tenant-scoped. The v1 schema rejects unknown fields and states.

## Alternatives considered

- Reuse the collector batch idempotency receipt: rejected because it acknowledges telemetry persistence, not application delivery.
- Use HTTP status alone: rejected because it cannot represent queueing, retries, expiry, or later acknowledgements.
- Treat accepted as delivered: rejected because transport acceptance does not prove destination receipt.
- Store free-form error messages: rejected because they can disclose payloads, credentials, or personal data.

## Consequences

The receipt contract is independent of transport and storage adapters. Observability, durable retry/dead-letter handling, and cross-SDK conformance can build on this stable contract. Implementations must provide tenant authorization before exposing receipt data. The initial contract does not itself implement a queue, multi-tenant storage, or a delivery transport.
