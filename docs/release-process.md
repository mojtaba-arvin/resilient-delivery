# Release Process

## Versioning

The root package and Rust collector versions must match. Releases use annotated tags named `vMAJOR.MINOR.PATCH`. The release manifest records the tag, commit, and component versions.

## Linux workstation evidence runner

The `workstation-runner-image.yml` workflow publishes a multi-architecture Linux runner to GHCR from `Dockerfile.workstation`. The image contains a source-pinned repository snapshot and the complete test toolchain. The operator does not clone or mount the repository; the host needs Bash, curl, Docker Engine and a GitHub PAT. The launcher fetches one Bash entrypoint, authenticates to private GHCR using an ephemeral Docker config, and runs the image with the Docker socket. It executes Stages 0, 1 and 3, then uploads sanitized JSON receipts to a uniquely tagged **draft prerelease** and comments on Issue #31. A post-publish GitHub-hosted preflight runs the same no-checkout command and validates the upload path, but is not owner-hardware evidence. This evidence release is not a product release and does not bypass the normal stable-release gates.

The GHCR package remains private by default. The workstation launcher authenticates with a classic PAT carrying `read:packages` using a temporary Docker config; no public package-visibility change is required. Record the immutable `sha-<source-commit>` image tag or its digest when reproducing a run. The runner needs a classic GitHub PAT with `public_repo` (or `repo`) and `read:packages`; never store it in the image, repository, or evidence archive.

## Pre-release checklist

1. All workstream PRs are reviewed and integrated.
2. Web SDK typecheck, unit tests, and build pass.
3. Rust format, Clippy, unit/integration tests, and release build pass.
4. Network-fault recovery scenarios pass in a disposable environment.
5. Security regression checks pass.
6. TLS ingress, secrets, storage permissions, and backup/restore are verified in the target environment.
7. OTLP gateway interoperability is tested with a real OTLP exporter.
8. Release notes and migration guidance are reviewed.

## Publish

After all source-level gates pass, increment both package versions, update CHANGELOG, and create and push `vX.Y.Z`. The workflow validates the tagged source and creates a **draft GitHub Release**; it does not publish publicly. Before publishing the draft, the release owner must complete `docs/release-readiness.md`, attach target-environment evidence, and record an **approved** decision. The workflow intentionally does not auto-increment versions or create tags.

## Stable-release block

Do not publish Stable while tenant data isolation, production TLS ingress, backup/restore drills, or sustained production benchmarks remain unverified. The release workflow is a source-validation gate only. It creates a draft to prevent a tag push from silently becoming a public stable release; an operator must still complete and approve the target-environment evidence record before manually publishing the draft.

## Automated validation

Pull requests run the release-manifest syntax and unit checks. Tag publication remains a separate, gated workflow; a green PR check does not imply that production deployment gates have been completed.
