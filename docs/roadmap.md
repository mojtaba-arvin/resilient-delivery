# Product Roadmap

This roadmap distinguishes implemented code, conformance evidence, and publication state. See [SDK implementation and release status](sdk-status.md); an implemented SDK is not automatically conformance-verified or published.

## Current implementation tracks

- Web SDK: TypeScript Fetch client, local route selection, optional minimized observations, durable IndexedDB offline queue, and signed policy verification.
- Collector: authenticated Rust/Axum ingestion, bounded queue, transactional DuckDB writes, idempotency receipts, retention, and Parquet snapshots.
- Node SDK: private workspace package with typed declarations, dependency-free Fetch client, configured-origin failover, idempotency-aware retry, CI tests, and semantic-version compatibility baseline. It is not published to npm.
- Python SDK: dependency-free synchronous client using explicit application-owner origins, bounded per-attempt timeout, safe failover, and server-enforced idempotency keys. Implementation and Python 3.11–3.13 CI are complete (PR #170); PyPI publication and package provenance remain separate future release decisions.
- Go SDK: standard-library client with caller-context cancellation, per-attempt deadlines, replay-safe retries, and an explicitly consented bounded in-memory telemetry queue. Implementation is merged (PR #174); module publication remains deferred.
- Cross-SDK conformance: versioned shared cases and adapters for Web, Node.js, Python, and Go are in progress (Issue #175). Compatibility is not declared until all applicable adapters and the real-collector replay path pass on an exact candidate commit.
- Policy distribution: Ed25519-signed immutable artifacts with monotonic publication.
- OTLP: JSON adapter plus optional OpenTelemetry Collector Contrib gateway for gRPC and HTTP ingestion.
- Operations: Docker deployment, optional Caddy TLS ingress, metrics, dashboard, benchmark and fault-lab tooling.

## Native SDK sequence

1. **Node.js implementation and CI stabilization — complete (PR #157):** typed declarations, semantic-version compatibility tests, failover/retry behavior, and CI integration are merged. The package remains private and is not published to npm; public package distribution and package-level provenance remain separate future release decisions.
2. **Python SDK — implementation complete (PR #170):** standard-library HTTP client, explicit origin allowlists, no implicit proxy/origin discovery, timeout and retry safety, and Python 3.11–3.13 CI matrix. PyPI publication and package provenance are not included.
3. **Go SDK — implementation complete (PR #174):** standard-library client, caller context cancellation, per-attempt deadlines, replay-safe retry, and an explicitly consented bounded in-memory telemetry queue. Go 1.26.x and 1.27.x passed CI; module publication remains deferred.
4. **Cross-SDK conformance — in progress (Issue #175):** execute one versioned case set against Web, Node.js, Python, and Go; run a controlled-fault real-collector replay/conflict test; publish an exact-source compatibility report. Runtime-specific non-applicability must be documented rather than silently skipped.
5. **Mobile SDKs:** only after the shared protocol, consent model, offline semantics, and security review are stable. Android and iOS implementations should use native persistence and platform background scheduling; neither should persist bearer credentials in a shared worker.

## Release principles

- Native SDKs are separate releases; their absence does not block the core web/collector release.
- Mobile SDKs must not be described as implemented until real-device offline, restart, and background-execution tests pass.
- Keep the public origin allowlist application-owner-controlled in every language.
- Claim cross-SDK compatibility only when the versioned report identifies the exact SDK source blob SHAs, runtime versions, selected cases, documented non-applicable cases, and real-collector E2E result.
- Local/self-hosted release readiness remains in progress pending the owner Linux workstation receipts and exact candidate-image evidence tracked in Issues #24 and #31; hosted CI is not a substitute. External production readiness is a separate optional operator decision.
