# ADR 0011: Versioned cross-SDK delivery conformance

- Status: Accepted
- Date: 2026-12-13
- Issue: #175
- Implementation: PR #177

## Context

Web, Node.js, Python, and Go implement the same configured-origin delivery contract in different runtimes. SDK-specific tests alone can drift: a retry count, allowed method, origin-security rule, or telemetry limit may change in one implementation without an equivalent assertion in the others. A green test job is not enough to claim cross-SDK compatibility unless the exact tested source and the shared contract can be identified.

The repository also needs to distinguish implemented SDK code, conformance evidence, package publication, and operational release acceptance. These are separate states.

## Decision

1. Keep a versioned, machine-readable conformance case set at `spec/conformance/v1/cases.json` as the single source of truth for shared cases, expected outcomes, and runtime applicability.
2. Require Web, Node.js, Python, and Go test adapters to read that case set. Do not copy expected statuses, retry counts, limits, or case applicability into independent fixtures.
3. For any change to an implemented SDK or the shared conformance contract, run all four implemented SDK adapters, the Rust collector checks, and the real-collector/Toxiproxy integration path. The aggregate compatibility-report job must depend on every applicable adapter and integration prerequisite; a skipped or failed prerequisite is not a pass.
4. Record the suite version, candidate and checkout commits, SDK source and adapter blob SHAs, runtime versions, selected cases, documented non-applicable cases, workflow run, and real-collector E2E outcome in a CI artifact.
5. Document runtime-specific non-applicability explicitly. Python's synchronous API has no request-scoped cancellation primitive; Node and Python do not emit SDK-managed telemetry. These differences do not weaken the guarantees applicable to the other SDKs.
6. Keep the delivery invariants aligned across SDKs: remote origins require HTTPS; HTTP is limited to loopback development; GET, HEAD, OPTIONS, PUT, and DELETE are retry-safe; other methods require a non-empty server-enforced `Idempotency-Key`; streaming bodies are never replayed; redirects are not followed; and caller cancellation is not retried where the runtime exposes it.
7. Treat conformance verification as regression evidence only. It does not authorize package publication, stable release, external production deployment, or a claim that owner-workstation acceptance is complete.

## Consequences

The shared case set makes cross-language drift visible and reviewable. An SDK behavior change can require broader CI than the individual SDK's own unit suite, including a real collector integration run. Runtime-specific behavior remains explicit rather than being hidden by skipped tests.

The compatibility report is tied to exact source revisions and is retained as a workflow artifact. It is not a signed release attestation and does not replace the repository's separate release-readiness evidence.

## Rejected alternatives

- **Independent per-SDK expected fixtures:** rejected because copied expectations drift and cannot establish one shared contract.
- **A report generated from source metadata without gating on actual test jobs:** rejected because it could label unexecuted adapters as passed.
- **Treating a green cross-SDK CI run as publication or production approval:** rejected because registry provenance, release authorization, deployment security, operational ownership, and workstation acceptance have separate gates.
