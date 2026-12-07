# Resilient Delivery Data Enablement Adoption Roadmap

**Decision:** Accept bounded, authorized local network-measurement imports for descriptive baselines while keeping delivery-system guarantees tied to controlled tests and operational evidence.

## Architecture decisions

- Reuse the existing RIPE Atlas importer/terms boundary, telemetry schema, measurement pipeline, controlled fault lab, collector benchmark, and Docker workflow.
- Treat user-provided files as a distinct source class with explicit provenance, units, timestamps, coverage, and integrity.
- The initial path is local import of authorized aggregate measurements, not a generic telemetry lake, hosted ingestion service, or arbitrary live collector.
- Normalize deterministically and content-address the package. Never silently convert units or infer missing measurement semantics.
- Reject/exclude raw IPs, probe IDs, private hostnames, full URLs, credentials, and arbitrary event payloads from shareable outputs.
- Qualification is limited to descriptive measurement use; it does not prove SDK failover, retry correctness, idempotency, offline delivery, collector durability, production SLO, or capacity.
- Preserve zero-cost local Docker/Compose use. No paid service or external account is mandatory.

## Ordered roadmap

1. **Architecture record:** this document and [Issue #120](https://github.com/mojtaba-arvin/resilient-delivery/issues/120) establish the adoption decision.
2. **Local package import:** implement [Issue #118](https://github.com/mojtaba-arvin/resilient-delivery/issues/118) with bounded input, explicit schema/units, privacy rejection, provenance, and deterministic package identity.
3. **Self-hosted operator workflow:** connect the importer to the existing Docker/Compose experience and verify clean-directory operation without workstation package installation.
4. **Evidence separation:** keep controlled fault injection, collector benchmarks, and externally exposed deployment acceptance separate. Imported measurements are not delivery-system acceptance evidence.

## Acceptance boundary

An operator can import authorized aggregate measurements locally and receive a reproducible descriptive baseline with explicit source/vantage/route/time coverage. It does not validate production delivery guarantees or SLOs.
