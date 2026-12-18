# Delivery operation receipt v1

This contract describes one logical delivery operation. It is not the collector's HTTP 202 ingestion acknowledgement, a telemetry batch idempotency receipt, or proof that a consumer completed business processing.

## Identity and privacy

- `operation_id` is stable across retries and re-drive. It is the lookup and idempotency correlation key for this logical operation.
- `tenant_id`, `producer_id`, `consumer_id`, and `destination_ref` are opaque owner-defined identifiers. They are authorization references, not display names or URLs.
- `correlation_id` is optional application correlation metadata. `traceparent` is optional W3C Trace Context version 00; its trace ID and parent ID MUST both be non-zero. `tracestate` is optional and MUST be accompanied by a valid `traceparent`. `tracestate` is optional and MUST be accompanied by a valid `traceparent`.
- Receipts MUST NOT contain payloads, credentials, full destination URLs, IP addresses, stable device identifiers, or free-form exception text. Failure details are normalized to a bounded category and code.
- A receipt is scoped to the authenticated tenant. Implementations MUST authorize every read and update; possession or guessing of an operation ID is not authorization.

## Trace context propagation

- Preserve `tracestate` as an opaque, ordered list; do not reinterpret vendor values or reorder entries.
- Accept an empty value and empty list members, as required for interoperable header combination.
- A non-empty value is limited to 512 ASCII characters and 32 comma-separated members. Each non-empty member contains exactly one key/value separator.
- Keys follow Trace Context Level 2 grammar: a lowercase letter or digit first, followed by up to 255 lowercase letters, digits, underscores, dashes, asterisks, forward slashes, or at signs. Values contain 1–256 printable ASCII characters, excluding comma and equals; tabs and newlines inside a value are invalid; optional space/tab surrounding list members is ignored.
- Duplicate keys, malformed members, non-ASCII values, oversized values, and more than 32 members are rejected.
- `tracestate` is immutable across revisions of one receipt. A tracing adapter that mutates its active context must create the receipt from the resulting operation context rather than silently rewriting an existing receipt.

## Trace context propagation

- Preserve `tracestate` as an opaque, ordered list; do not reinterpret vendor values or reorder entries.
- Accept an empty value and empty list members, as required for interoperable header combination.
- A non-empty value is limited to 512 ASCII characters and 32 comma-separated members. Each non-empty member contains exactly one key/value separator.
- Keys follow the W3C simple-key or multi-tenant-key grammar. Values contain 1–256 printable ASCII characters, excluding comma and equals; a trailing space is invalid.
- Duplicate keys, malformed members, non-ASCII values, oversized values, and more than 32 members are rejected.
- `tracestate` is immutable across revisions of one receipt.

## Lifecycle

| State | Meaning | Terminal |
|---|---|---|
| `queued` | Durably accepted into the sender's delivery queue; no delivery attempt has started. | No |
| `attempted` | A delivery attempt is in progress or another bounded retry is scheduled. | No |
| `accepted` | The authorized destination transport accepted the operation. This does not prove consumer receipt or processing. | No |
| `delivered` | The destination delivery boundary confirmed receipt according to its adapter contract. This does not imply application-level business processing. | Yes |
| `failed` | A permanent failure or exhausted retry policy ended delivery. A normalized failure is required. | Yes |
| `expired` | The operation's expiry deadline elapsed before delivery completed. | Yes |

Allowed transitions:

- `queued -> attempted | failed | expired`
- `attempted -> attempted | accepted | delivered | failed | expired`
- `accepted -> delivered | failed | expired`
- Terminal states have no outgoing transitions.
- `attempted -> attempted` represents a retry. The attempt count and retry count must both increase; the stable operation ID does not change.
- The first `queued -> attempted` transition sets attempt_count to 1 and retry_count to 0.
- A terminal failure records only a normalized category/code. Transient failures remain non-terminal while retry policy permits another attempt.

## Revision and acknowledgement semantics

Every changed receipt increments `revision` by exactly one. Repeating the same revision with identical content is an idempotent duplicate. The same revision with different content is a conflict. An older revision is stale and MUST NOT overwrite a newer receipt. A newer revision must be the next revision and follow the transition table; otherwise it is rejected.

A delayed or out-of-order acknowledgement is therefore harmless: stale revisions are ignored, duplicate acknowledgements are no-ops, and conflicting or illegal updates are rejected deterministically. The transport adapter must map its own acknowledgement boundary to `accepted` or `delivered`; it must never label mere enqueue/HTTP acceptance as consumer processing.

## Time and counters

All timestamps are RFC 3339 date-time strings with an explicit UTC offset. `created_at` is immutable. `updated_at` advances with every accepted revision. `expires_at` is immutable. Counters are non-negative integers; queued receipts start at zero attempts and retries. The retry count cannot exceed the attempt count.

## Compatibility

The canonical machine-readable schema is [delivery-receipt-v1.schema.json](delivery-receipt-v1.schema.json). Canonical JSON examples for success, retry, permanent failure, expiry, duplicate acknowledgement, and an ambiguous transport outcome are in [spec/examples/delivery-receipt-v1.json](examples/delivery-receipt-v1.json); the Node contract suite validates these fixtures and their state transitions. Unknown fields are rejected in v1. Additive fields require a new schema version or an explicitly negotiated compatible version; consumers must not silently reinterpret unknown states. Operation receipts are separate from minimized telemetry observations and collector batch receipts.
