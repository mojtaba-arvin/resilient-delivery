# Resilient Delivery Python SDK

See [the SDK status matrix](../docs/sdk-status.md): implementation, cross-SDK conformance, and publication are tracked as separate states. Cross-SDK conformance v1.0.0 is verified in [PR #177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177); see the [exact-source CI report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240).
A synchronous, dependency-free Python client for the Resilient Delivery HTTP protocol.

## Requirements

- Python 3.11 or newer
- Standard library only

## Install locally

From the repository root:

```sh
python -m pip install ./sdk-python
```

The package is not published to PyPI. Installation above is for local development and evaluation only.

## Configure explicit origins

```python
from resilient_delivery import create_client

client = create_client(
    "https://api.example.com",
    fallback_origins=["https://api-backup.example.com"],
    timeout=5.0,
)
response = client.get("/v1/health")
if response.status == 200:
    print(response.body.decode("utf-8"))
```

Origins are application-owner supplied. The SDK never discovers, generates, or infers service origins. Remote origins must use HTTPS; HTTP is accepted only for loopback development.

## Retry safety

GET, HEAD, OPTIONS, PUT, and DELETE may fail over. Other methods require a non-empty `Idempotency-Key` header and server-side enforcement of that key. Bodies must be replayable bytes or strings. File streams and other non-replayable bodies are rejected when more than one attempt is configured.

Only network/timeout failures and HTTP 408, 425, 429, 500, 502, 503, and 504 trigger failover. Other responses, including redirects, are returned without following them. Each attempt has its own timeout. The synchronous API can be interrupted by the caller with normal Python thread/process cancellation; it does not create background workers.

The response exposes status, headers, bytes body, and the exact request URL. The SDK does not automatically emit telemetry. Applications remain responsible for consent and for sending only minimized observations defined by the shared schema.

## Tests

```sh
python -m unittest discover -s sdk-python/tests -v
```

This SDK is an implementation milestone, not a PyPI publication or release approval.
