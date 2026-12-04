# RIPE Atlas public measurement importer

## Decision

Use RIPE Atlas as an optional external network-condition source for controlled
benchmark preparation. Do not make it a runtime dependency of the SDK, collector,
offline queue, or local Docker acceptance path.

## Access and source

- Official API documentation: https://atlas.ripe.net/docs/
- Measurement result endpoint:
  `https://atlas.ripe.net/api/v2/measurements/{measurement_id}/results/`
- Public measurement explorer: https://atlas.ripe.net/measurements/
- Public result retrieval does not require credentials for measurements whose
  results are publicly visible. Some measurements or query patterns may be
  restricted; verify visibility before use and obey published API limits.
- A measurement ID must be selected by the operator. The importer does not
  discover targets, probes, origins or network paths.

## Run

Use the built-in public IPv4 ping measurement **1009** (`a.root-servers.net`) as a reproducible starting point, or choose another explicitly public ping measurement. The official built-in-measurements catalog lists ID 1009 and its target. The example below covers 2026-12-03 through 2026-12-04; replace the bounded Unix-time window for later runs:

```sh
node scripts/ripe-atlas-import.mjs 1009 1796277600 1796364000 /tmp/ripe-atlas.json
```

The importer requests public probe results only, follows same-origin pagination,
retries HTTP 429/503 responses up to three times using bounded Retry-After delays,
rejects non-canonical pagination URLs, and writes a normalized JSON snapshot. It does not install dependencies.

## Terms of use

RIPE Atlas Service Terms and Conditions permit research use of RIPE Atlas Data, but state that **commercial use requires prior permission from RIPE NCC**. This importer and its CI smoke are limited to ephemeral development/research validation. Do not ship RIPE Atlas results as product data, persist them in customer-facing datasets, redistribute snapshots, or use them for commercial performance claims without first obtaining written permission from RIPE NCC. The workflow does not upload or commit the fetched sample.

Terms: https://www.ripe.net/about-us/legal/ripe-atlas-service-terms-and-conditions/

## Privacy and interpretation

RIPE result rows can include probe identifiers and IP addresses. The importer
aggregates observations by timestamp and intentionally discards probe IDs,
source/destination IP addresses and raw probe metadata. The output retains only
measurement ID, timestamp, aggregate RTT/loss metrics and sample count. Do not
add probe-level records to repository fixtures or telemetry storage.

This data describes Internet measurement conditions. It does not directly prove
SDK failover, retry correctness, offline queue delivery, idempotency, or
collector durability. Those remain validated by controlled Toxiproxy/netem
experiments and SDK/collector telemetry. Preserve bounded windows, retrieval
timestamps, source IDs and checksums for every fixture release.
