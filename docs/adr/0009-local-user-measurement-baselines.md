# ADR 0009: Local user-owned network measurement baselines

- **Status:** Accepted for implementation planning
- **Date:** 2026-12-06
- **Tracking:** [Issue #118](https://github.com/mojtaba-arvin/resilient-delivery/issues/118)
- **Related:** ADR 0003 (network fault lab), ADR 0005 (security boundaries), ADR 0008 (tenant isolation), Issue #102 (RIPE Atlas public-measurement importer).

## Context

Resilient Delivery already has several distinct forms of network-related data and evidence:

1. **Customer telemetry:** minimized delivery observations accepted by the authenticated collector at /v1/telemetry/batches and stored transactionally in DuckDB. This is operational product telemetry under opt-in/consent and per-collector credential/storage boundaries.
2. **Controlled fault experiments:** Toxiproxy and Linux netem scenarios that deliberately inject latency, partition, reset and packet loss into a disposable local lab. These test delivery behavior under known conditions.
3. **External measurement context:** the completed Issue #102 RIPE Atlas importer fetches optional public ping measurements, aggregates observations by timestamp, and discards probe IDs and IP addresses. Its use remains ephemeral/research-only under the recorded RIPE Atlas terms; prior permission is required for commercial use.
4. **Collector benchmark output:** local engineering measurements of the collector itself, including committed throughput, latency, resource and database-growth receipts.

An operator may also have authorized network measurement data from their own environment. The current public RIPE importer is provider-specific, and collector telemetry/benchmark data are not generic sources for an external network baseline. A local package can make the product useful with operator-owned measurements without introducing another online provider or changing its runtime telemetry contract.

## Decision

### 1. Add a local, offline measurement-package input

The first BYOD source is a user-supplied local JSON package that is already aggregated and privacy-minimized. It is not a generic raw packet/flow/probe importer.

The normalized schema is versioned and includes only the fields needed for descriptive baseline analysis:
- collection timestamp with explicit unit and time window;
- aggregate average/minimum/maximum RTT and packet-loss rate;
- positive sample count and declared measurement method;
- source classification and non-identifying provenance;
- schema version, resource size and SHA-256 integrity.

The schema must reject unknown fields rather than silently preserve potentially identifying endpoint metadata. Do not retain IP addresses, probe IDs, private hostnames, full URLs, credentials, request/response bodies or arbitrary customer payloads.

### 2. Keep the first implementation local-first

A local CLI validates/imports an operator-provided package without contacting the network. It writes deterministic, content-addressed normalized output to an explicitly chosen local path. No catalog, account plane, shared storage, queue, hosted service or remote source discovery is required.

The input contract should be straightforward enough that operators can convert existing measurements to the documented format. Source-specific adapters may be added later only for a named, permitted source and a concrete user need.

### 3. Preserve separate data lanes

The new measurement package is not sent to /v1/telemetry/batches and is not mixed with customer telemetry or dashboard metrics.

- Customer telemetry stays authenticated, consented, minimized and stored under the collector's existing process/volume/credential boundary.
- Controlled fault-injection outputs remain tied to an explicit Toxiproxy/netem scenario and exact test run.
- External sources retain source-specific access and licensing restrictions.
- User-supplied measurement packages remain private/local unless the operator explicitly chooses a safe, sanitized export.

### 4. Qualify only the claim the data supports

A user-supplied measurement package can support descriptive analysis of measured network conditions in its declared collection window and method. It may help an operator understand a baseline or compare measurement windows.

It does not by itself prove:
- SDK failover or retry correctness;
- idempotency or no-duplicate delivery;
- offline queue durability;
- collector commit/recovery behavior;
- target-hardware capacity;
- production availability, SLO or production performance.

Those claims remain based on controlled fault injection, SDK/collector acceptance, and the target-environment evidence defined in release readiness. External network observations must not replace causal experiments.

### 5. Preserve source rights and privacy

The operator must have authority to process the supplied measurements and must remove identifiers before import. The project does not infer consent, permission, or redistribution rights from possession of a file.

The existing RIPE Atlas importer remains unchanged. Its public/research-only and commercial-permission restrictions continue to apply; user-owned data cannot be used to circumvent or relabel RIPE terms. External data acquisition, customer telemetry, and local user baselines each retain separate provenance and policy.

## Alternatives considered

### Make RIPE Atlas the only measurement source

Rejected as a product dependency. It is optional external context with its own API and terms, and it does not represent every user's route, ISP, destination, geography or operating environment.

### Send imported measurements into the collector

Rejected. The collector endpoint is for minimized product delivery telemetry, not arbitrary external network measurement datasets. Mixing these data lanes would weaken semantics, privacy, retention and customer telemetry isolation.

### Use customer telemetry as network benchmark data

Rejected. Customer telemetry intentionally excludes endpoint/IP/device identifiers and records application delivery outcomes. It is neither raw network measurement nor a controlled experimental baseline.

### Use RIPE observations to prove SDK correctness

Rejected. Correlation with public network conditions does not establish failover causality or idempotent retry correctness. Keep controlled Toxiproxy/netem tests for those claims.

### Build a hosted measurement workspace

Deferred. A local file workflow is enough for the first user need. A hosted workspace would add storage, tenancy, retention, authorization and operational responsibilities without evidence that they are needed.

## Consequences

- Users can use authorized measurement data they already possess for descriptive local baselines.
- The RIPE Atlas importer, its terms and its existing regression tests remain intact.
- Customer telemetry, benchmark receipts, external network data and controlled fault scenarios remain distinct data classes.
- The feature has a small local schema/CLI surface and no mandatory network access.
- Reports state source, window, method and evidence limitations; no delivery reliability claims are inferred from descriptive measurements.

## Revisit when

Add another source adapter only when a specific provider/file format is named, its rights/access and privacy implications are reviewed, and the normalized schema can preserve its semantics without endpoint identifiers. Consider shared storage or a hosted catalog only after a concrete multi-operator collaboration requirement and a separate tenancy/retention design.
