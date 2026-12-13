# Resilient Delivery Go SDK

See [the SDK status matrix](../docs/sdk-status.md): implementation, cross-SDK conformance, and publication are tracked as separate states. Cross-SDK conformance v1.0.0 is verified in [PR #177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177); see the [exact-source CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240).
A standard-library-only Go client for explicit-origin failover, caller cancellation, per-attempt deadlines, and replay-safe retries.

## Requirements

- Go 1.26 or newer
- No third-party Go module dependencies

The CI matrix covers the currently supported Go 1.26 and 1.27 release lines.

## HTTP client

```go
package main

import (
	"context"
	"fmt"
	"net/http"
	"time"

	resilientdelivery "github.com/mojtaba-arvin/resilient-delivery/sdk-go"
)

func main() {
	client, err := resilientdelivery.NewClient(resilientdelivery.ClientOptions{
		PrimaryOrigin:   "https://api.example.com",
		FallbackOrigins: []string{"https://api-backup.example.com"},
		Timeout:         5 * time.Second,
	})
	if err != nil {
		panic(err)
	}

	ctx, cancel := context.WithTimeout(context.Background(), 8*time.Second)
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, "/v1/health", nil)
	if err != nil {
		panic(err)
	}
	response, err := client.Do(req)
	if err != nil {
		panic(err)
	}
	defer response.Body.Close()
	fmt.Println(response.StatusCode)
}
```

Only application-owner-configured origins are used. Remote origins must use HTTPS; HTTP is accepted only for loopback development. Request paths must remain on the configured origin. Redirects are returned to the caller and never followed automatically.

GET, HEAD, OPTIONS, PUT, and DELETE may fail over. Other methods require a non-empty `Idempotency-Key` header and server-side enforcement of that key. Request bodies are replayed only when `http.Request.GetBody` is available. A streaming body without `GetBody` is sent at most once. Each origin attempt has its own bounded timeout, and the caller's context can cancel the request and retry delay.

## Minimized observation queue

Telemetry is disabled unless the application explicitly enables consent:

```go
queue, err := resilientdelivery.NewObservationQueue(resilientdelivery.QueueOptions{
    Consent: true,
    MaxItems: 256,
    MaxAge: 24 * time.Hour,
})
if err != nil {
    panic(err)
}
_, err = queue.Enqueue(resilientdelivery.DeliveryObservation{
    SchemaVersion: 1,
    RouteIndex: 0,
    Outcome: "success",
    DurationMs: 42,
    Status: 200,
})
```

The queue accepts only the versioned minimized `DeliveryObservation` fields from `spec/telemetry-v1.schema.json`. It rejects arbitrary payloads and does not include URLs, IP addresses, user/device identifiers, credentials, or request/response bodies.

The queue is bounded by item count and age, lives only in memory, and is cleared when consent is revoked. It starts no background worker and never sends telemetry automatically. The application supplies a sender to `Flush`; the same idempotency key is reused when a failed delivery is retried. Process restart loses queued observations.

## Tests

From this directory:

```sh
go test -race ./...
go vet ./...
```

The package is source-only and is not published to a Go module proxy as a versioned release. Registry publication, package provenance, and stable release approval are separate decisions.
