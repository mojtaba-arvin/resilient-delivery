# ADR 0010: Go SDK client and bounded observation queue

- Status: Accepted
- Date: 2026-12-13
- Issue: #173
- Implementation: PR #174, merged 2026-12-13 at `aa48b22c5c6aac809707dbfbb7ec092bfa4d1efe`
- Conformance follow-up: #175

## Context

The product roadmap calls for a native Go SDK after the Node and Python implementations. The SDK must preserve the application's explicit origin allowlist, conservative retry semantics, caller-controlled cancellation, minimized telemetry contract, and zero-cost dependency posture. Go's current supported major release lines are 1.26 and 1.27; the module should test both.

The collector accepts only the versioned `DeliveryObservation` shape in `spec/telemetry-v1.schema.json`. It does not accept arbitrary logs, request/response bodies, stable user/device identifiers, IP addresses, or full URLs.

## Decision

- Add a source module under `sdk-go/` using only the Go standard library.
- Require Go 1.26 or newer and test the currently supported 1.26.x and 1.27.x release lines in CI.
- Require application-owner-configured origins. Remote origins use HTTPS; HTTP is allowed only for loopback development.
- Resolve every request against the configured origin set and reject origin escape, URL credentials, and redirects. Redirect responses are returned to the caller without following them.
- Use the caller's `context.Context` for cancellation and apply a finite timeout independently to each origin attempt.
- Retry only safe methods or requests carrying a non-empty `Idempotency-Key`. A request body is replayed only when `http.Request.GetBody` is available. The server remains responsible for enforcing idempotency keys.
- Provide an in-memory observation queue that is disabled until explicit consent, bounded by item count and age, and restricted to the versioned minimized observation type. The caller supplies the sender; the SDK starts no background worker and performs no automatic telemetry transport.
- Do not persist credentials or telemetry and do not publish the package as part of this implementation.

## Consequences

The Go SDK has a clear native cancellation and timeout contract without external dependencies. Streaming request bodies are not replayed. The telemetry queue is intentionally volatile: process restart loses queued observations, and callers decide when and how to send them. A queue sender must reuse the supplied idempotency key when retrying an ambiguous delivery result.

Package registry publication, trusted publishing, provenance, and stable release approval remain separate decisions. The implementation is merged and its Go 1.26.x / 1.27.x CI passed. Cross-SDK conformance is tracked separately in Issue #175; the shared suite must verify applicable Web, Node.js, Python, and Go cases before any cross-SDK compatibility claim.