# Local user-owned network measurement packages

Resilient Delivery can import an operator-owned JSON file containing **already aggregated** network observations. The importer is local and offline: it does not contact RIPE Atlas, discover targets, send data to the collector, or upload measurements.

## Supported package v1

The input must contain exactly these fields (unknown fields are rejected):

```json
{
  "schema_version": 1,
  "source": {
    "classification": "user_owned_aggregate",
    "measurement_method": "icmp_ping",
    "provenance": {
      "kind": "operator_supplied",
      "label": "office-baseline"
    }
  },
  "collection_window": {
    "start_epoch_ms": 1700000000000,
    "stop_epoch_ms": 1700000060000
  },
  "timestamp_unit": "unix_ms",
  "rtt_unit": "ms",
  "packet_loss_unit": "ratio",
  "rows": [
    {
      "timestamp_ms": 1700000000000,
      "avg_rtt_ms": 12.5,
      "min_rtt_ms": 10,
      "max_rtt_ms": 15,
      "packet_loss_rate": 0.02,
      "sample_count": 50
    }
  ]
}
```

- Timestamps are Unix epoch milliseconds and must be strictly increasing and inside the declared collection window.
- RTT values are finite, non-negative milliseconds and must satisfy min ≤ average ≤ max.
- Packet loss is a ratio in [0, 1]; sample counts are positive integers.
- The method is a short lowercase identifier. The provenance label is a non-identifying lowercase slug.
- The file is limited to 4 MiB and 100,000 rows. The package must contain at least one row.
- The importer adds SHA-256 integrity metadata for the canonical rows and normalized package. If input integrity metadata is supplied, every digest and byte count is verified before output.

Do not include IP addresses, probe IDs, private hostnames, full URLs, credentials, request/response bodies, stable device identifiers, or arbitrary payload fields. Unknown keys fail closed. The provenance label is not a place to put endpoint or customer identifiers.

## Import and validate

Node.js 22 or newer is required. No Git checkout, network access, provider account, or additional package installation is needed beyond the repository's existing Node runtime.

```sh
node scripts/network-measurement-package.mjs import ./measurements.json ./measurements.normalized.json
node scripts/network-measurement-package.mjs validate ./measurements.normalized.json
```

Import writes a normalized, content-addressed package to the explicit output path with owner-only permissions. Publication refuses to replace an existing file and uses a same-directory temporary file plus atomic no-overwrite linking. Keep the input and normalized output in a private local directory. The CLI prints only a summary and digests, not source rows or file paths.

## Qualification boundary

A valid package is qualified for **descriptive baseline analysis only**, within its declared measurement method and collection window. It does not prove SDK failover, retry correctness, idempotency, offline delivery, collector durability, production availability, SLOs, capacity, or representative route coverage. Those require controlled Toxiproxy/netem experiments and the separate SDK/collector acceptance evidence.

The package is never sent to `/v1/telemetry/batches`. It remains distinct from customer telemetry, collector benchmark receipts, controlled fault-injection outputs, and RIPE Atlas observations. RIPE Atlas terms and its existing ephemeral/research-only handling are unchanged.
