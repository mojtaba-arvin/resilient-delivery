# Resilient Delivery Node SDK

See [the SDK status matrix](../docs/sdk-status.md): implementation, cross-SDK conformance, and publication are tracked as separate states. Cross-SDK conformance v1.0.0 is verified in [PR #177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177); see the [exact-source CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240).
A dependency-free Node.js Fetch client with explicit-origin failover, per-attempt deadlines, and conservative retry rules.

## Requirements

- Node.js 22 or newer
- A Fetch implementation (Node.js global Fetch is used by default)

## API

```js
import { createResilientClient } from "resilient-delivery-node-sdk";

const resilientFetch = createResilientClient({
  primaryOrigin: "https://api.example.com",
  fallbackOrigins: ["https://api-backup.example.com"],
  timeoutMs: 5000,
  maxAttempts: 2,
});

const response = await resilientFetch("/v1/items", {
  method: "GET",
  headers: { accept: "application/json" },
});
```

The client never discovers origins implicitly. It tries only the primary origin and the fallback origins supplied by the application owner. Remote origins always require HTTPS; HTTP is allowed only for localhost or loopback IPs. Origins must be origin-only URLs.

Retries are limited to GET, HEAD, OPTIONS, PUT, and DELETE requests, or other requests carrying a non-empty `Idempotency-Key`. Streaming request bodies are not replayed. Redirects are rejected so a request cannot silently leave the configured origin set.

The package currently remains private while its public registry name and trusted-publishing configuration are confirmed. The declarations and package export map are included in the package surface and validated in CI.
