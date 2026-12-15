# Product Roadmap

This roadmap distinguishes implemented code, conformance evidence, and publication state. See [SDK implementation and release status](sdk-status.md); an implemented SDK is not automatically conformance-verified or published.

## Current implementation tracks

- Web SDK: TypeScript Fetch client, local route selection, optional minimized observations, durable IndexedDB offline queue, and signed policy verification.
- Collector: authenticated Rust/Axum ingestion, bounded queue, transactional DuckDB writes, idempotency receipts, retention, and Parquet snapshots.
- Node SDK: private workspace package with typed declarations, dependency-free Fetch client, configured-origin failover, idempotency-aware retry, CI tests, and semantic-version compatibility baseline. It is not published to npm.
- Python SDK: dependency-free synchronous client using explicit application-owner origins, bounded per-attempt timeout, safe failover, and server-enforced idempotency keys. Implementation and Python 3.11–3.13 CI are complete (PR #170); PyPI publication and package provenance remain separate future release decisions.
- Go SDK: standard-library client with caller-context cancellation, per-attempt deadlines, replay-safe retries, and an explicitly consented bounded in-memory telemetry queue. Implementation is merged (PR #174); module publication remains deferred.
- Cross-SDK conformance: v1.0.0 shared cases and adapters for Web, Node.js, Python, and Go are **verified** in [PR #177](https://github.com/mojtaba-arvin/resilient-delivery/pull/177). All four adapters, Rust collector validation, and real-collector/Toxiproxy integration passed on candidate `d8fad59ef08fd5fefac180c502a73d8ca6c68a23`; the [exact-source compatibility report](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240) is retained as a CI artifact.
- Policy distribution: Ed25519-signed immutable artifacts with monotonic publication.
- OTLP: JSON adapter plus optional OpenTelemetry Collector Contrib gateway for gRPC and HTTP ingestion.
- Operations: Docker deployment, optional Caddy TLS ingress, metrics, dashboard, benchmark and fault-lab tooling.

## Native SDK sequence

1. **Node.js implementation and CI stabilization — complete (PR #157):** typed declarations, semantic-version compatibility tests, failover/retry behavior, and CI integration are merged. The package remains private and is not published to npm; public package distribution and package-level provenance remain separate future release decisions.
2. **Python SDK — implementation complete (PR #170):** standard-library HTTP client, explicit origin allowlists, no implicit proxy/origin discovery, timeout and retry safety, and Python 3.11–3.13 CI matrix. PyPI publication and package provenance are not included.
3. **Go SDK — implementation complete (PR #174):** standard-library client, caller context cancellation, per-attempt deadlines, replay-safe retry, and an explicitly consented bounded in-memory telemetry queue. Go 1.26.x and 1.27.x passed CI; module publication remains deferred.
4. **Cross-SDK conformance v1 — complete (PR #177):** all applicable shared cases pass for Web, Node.js, Python, and Go; runtime-specific non-applicability is documented; controlled-fault real-collector replay/conflict checks and the exact-source compatibility report passed. This does not authorize SDK package publication.
5. **Mobile SDKs:** only after the shared protocol, consent model, offline semantics, and security review are stable. Android and iOS implementations should use native persistence and platform background scheduling; neither should persist bearer credentials in a shared worker.

## Remaining gated work

- **Collector candidate image evidence — Issue #100:** PR [#188](https://github.com/mojtaba-arvin/resilient-delivery/pull/188) merged signed GitHub artifact attestation and BuildKit SBOM generation into the version-tag workflow. The attestation is verified against the exact OCI digest, tag source SHA/ref, and signer workflow; the release manifest records the attestation URL. PR [#189](https://github.com/mojtaba-arvin/resilient-delivery/pull/189) documents this evidence chain. Operational acceptance still requires an explicitly authorized version-tag run and read-back of the digest and draft-release assets. No collector version tag or candidate image has been published by this work.
- **Local/self-hosted acceptance — Issues #24 and #31:** owner Linux workstation Stages 0, 1, and 3 receipts remain outstanding. The cross-SDK candidate [CI run #49136386240](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49136386240) passed Compose, tenant-isolation, backup/restore, TLS/OTLP, and SDK/collector integration checks. Current protected-main baseline after PR #202 is `f3b64a16a350f5dd544175c58bda2699717eb99f`; exact-main CI [#49456959897](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49456959897) passed. The source-pinned workstation runner image publication is running in [#49456959895](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49456959895); its automatic hosted preflight is regression evidence only. Owner-workstation Stages 0/1/3 receipts remain outstanding and are not replaced by hosted CI. The local release path requires no paid cloud account or public domain.
- **Mobile SDKs:** Android and iOS remain planned. Start only with platform-specific persistence/background-execution design, consent/security review, and real-device offline/restart validation; do not infer mobile compatibility from the Web/Node/Python/Go conformance result.
- **Optional external production profile — Issue #97:** not started. No provider, domain, paid infrastructure, public pilot, or external deployment is authorized or required for the local/self-hosted path.
- **Gateway and branch lifecycle:** PR [#190](https://github.com/mojtaba-arvin/resilient-delivery/pull/190) pins the published Gateway RC.5 commit. Gateway GH-022 qualification was reverified on 2026-12-15 for this target installation with Actions:write, Contents:write, Administration:read, Issues:read, and Pull requests:read. Gateway GH-005 removed the superseded `docs/24-refresh-main-acceptance-baseline` ref after confirming its remaining roadmap wording was obsolete. PR [#205](https://github.com/mojtaba-arvin/resilient-delivery/pull/205) merged the RC.1 changelog and roadmap preparation as `471524a9f9328b0a00eeaa165adf21b03fc97a46`; GitHub auto-deleted its source branch. The verified branch inventory at that checkpoint contained only protected `main`, with no open PRs. The old Bootstrap dev22 template-update branch was superseded and discarded; a new template sync requires a reviewed Gateway release whose GH-021 contract supports the newer Bootstrap dev24 source.
- **SDK package publication:** Node.js, Python, and Go remain unpublished; conformance verification is not a package-release authorization.

## Release principles

- Native SDKs are separate releases; their absence does not block the core web/collector release.
- Mobile SDKs must not be described as implemented until real-device offline, restart, and background-execution tests pass.
- Keep the public origin allowlist application-owner-controlled in every language.
- Claim cross-SDK compatibility only when the versioned report identifies the exact SDK source blob SHAs, runtime versions, selected cases, documented non-applicable cases, and real-collector E2E result.
- Local/self-hosted release readiness remains in progress pending the owner Linux workstation receipts and exact candidate-image evidence tracked in Issues #24 and #31; hosted CI is not a substitute. External production readiness is a separate optional operator decision.
