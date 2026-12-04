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

Choose an explicitly public ping measurement and a bounded Unix-time window:

```sh
node scripts/ripe-atlas-import.mjs 12345678 1796000000 1796086400 /tmp/ripe-atlas.json
```

The importer follows same-origin pagination, rejects non-canonical pagination
URLs, and writes a normalized JSON snapshot. It does not install dependencies.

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
