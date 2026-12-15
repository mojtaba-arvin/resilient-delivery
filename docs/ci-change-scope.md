# CI change-scope policy

CI selects validation from the complete changed-path set, not from a branch name. The same classifier is used for pull requests and pushes to `main`.

## Event behavior

| Event / change | Validation |
| --- | --- |
| Markdown-only change (`.md`, `.mdx`, `.rst`, `.txt`; outside `.github/`) | `git diff --check`; no compiler, package install, browser, container, or integration suite |
| Repository-governance-only change | Focused policy-integrity test, JSON parsing, issue-template YAML parsing, and diff whitespace check |
| Mapped product-area change | Only the suites mapped below; multiple changed areas select multiple suites |
| Mixed mapped and unmapped changes | Full baseline only; no partial matrix is trusted to cover unknown files |
| Unknown file, shared manifest/configuration, workflow change, empty diff, or unavailable comparison range | Full baseline (fail closed) |
| Pull-request title/body edit without base retargeting, or `ready_for_review` | PR metadata/security checks only; code suites are not repeated |
| Pull-request base retargeting | Reclassify the complete diff; unknown changes fall back to full baseline |
| `workflow_dispatch` | Full baseline |
| Push to `main` | Same path classifier as a pull request; only relevant suites run |

## Lightweight governance allowlist

Governance-only changes are limited to:

- `.github/ISSUE_TEMPLATE/**`
- `.github/PULL_REQUEST_TEMPLATE.md`
- `.github/engineering-policy.json`
- `AGENTS.md`
- `bootstrap-manifest.json`
- `scripts/engineering-policy-integrity.test.mjs`

Markdown documentation may accompany these files. The shared change-scope job runs `git diff --check` once for every comparable diff. The focused governance job validates the policy-integrity fixtures, parses both JSON manifests, and parses issue-template YAML.

## Product-area suite mapping

| Changed paths | Selected validation |
| --- | --- |
| `sdk-web/**` | Web SDK + browser compatibility |
| `sdk-node/**` | Web SDK + protocol expansion |
| `sdk-python/**` | Python SDK |
| `sdk-go/**` | Go SDK (Go 1.26.x and 1.27.x) |
| `integration/**` | OTLP integration + protocol expansion |
| `collector/**` | Rust collector + container image + security hardening + network resilience + OTLP integration (and required web SDK artifact) |
| `scripts/policy-publisher*` | Policy publisher |
| `scripts/benchmark-*`, `scripts/fault-proxy*` | Performance lab + Rust collector benchmark execution |
| `scripts/network-resilience-*` | Network resilience lab + Rust collector artifact |
| `scripts/security-check*` | Security hardening + Rust collector |
| `scripts/browser-compatibility*` | Web SDK artifact + browser compatibility |
| `scripts/release-manifest*` | Release documentation |
| `scripts/backup-restore*` | OTLP integration + container image + security hardening + required Rust/web artifacts |
| `scripts/compose-smoke.mjs`, `scripts/sdk-collector-integration.mjs`, Dockerfiles, `docker-compose.*`, `compose.*`, Caddy/OTel config, `deploy/**` | Container image + required Rust/web artifacts |
| `examples/node-sdk.mjs` | Protocol expansion |
| `examples/web-sdk.mjs` | Web SDK |

Shared dependency manifests, root-level application code, workflow definitions, and any path not explicitly mapped select the full baseline. If one file is unknown, the classifier discards the partial matrix and selects the full baseline. Mapped changes spanning multiple components select the union of their suites; Markdown accompanying a mapped source change does not convert it to docs-only. The classifier uses `--no-renames`, so Git presents a rename as old-path deletion plus new-path addition and both sides are classified.

## Required checks and security boundaries

- `required-checks` remains the stable aggregate check and rejects failed executed suites or a PR with no validation suite.
- Commit-message validation, branch-name validation, commit identity, and trusted `pull_request_target` policy gates remain independent PR checks.
- Workflow syntax/actionlint validation runs when `.github/workflows/**` or its trusted validator scripts change; its lightweight scope detector still runs for other PRs.
- Path classification uses a NUL-delimited complete diff, runs `git diff --check` once in the shared classifier job, and includes executable boundary assertions for docs, governance, each representative product area, mixed unknown paths, and empty diffs.
- Missing comparison data never means “no changes”: it selects the full baseline.
- Rust caches are still written only by pushes to `main`; pull requests restore but do not publish branch-specific caches. The collector cache namespace is versioned when compiler-output policy changes, and `CARGO_INCREMENTAL=0` is applied consistently to CI and release consumers so incremental-enabled artifacts are not mixed with the new cache. See [CI performance baseline and experiments](ci-performance-baseline.md).

This policy deliberately favors a full baseline over a false-negative path classification. Extend the mapping only when the focused suite actually covers the changed component and its required artifacts.

The focused Go SDK suite runs race-enabled tests and `go vet` on Go 1.26.x and 1.27.x. The full baseline also runs those checks on Go 1.27.x so mixed or unclassified changes cannot omit the Go package.

## Workstation runner image publishing

The multi-architecture workstation image is not a general post-push check. It rebuilds only when its baked runtime inputs change: `Dockerfile.workstation`, workstation/root Dockerfiles, Compose and runtime configuration, dependency manifests, `sdk-web/**`, `collector/**`, or the runner's baseline/entrypoint/Compose/benchmark scripts and their imported helpers.

- Documentation, CI workflow edits, and unrelated application changes do not publish a new image.
- A change to `scripts/workstation-readiness.sh` runs the bounded preflight against the latest published image; it does not rebuild the image because this launcher is fetched at the exact source SHA.
- A successful image publish on `main` triggers preflight against that immutable `sha-<commit>` image.
- `workflow_dispatch` remains available for an intentional manual image publish or preflight.

This keeps the image and preflight lifecycles aligned with their actual inputs rather than every commit to `main`.
