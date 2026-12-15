# Release Process

## Versioning

The root package and Rust collector versions must match. Releases use annotated tags named `vMAJOR.MINOR.PATCH`. The release manifest records the tag, commit, and component versions.

## Collector candidate image evidence

A version-tag run publishes the collector image to GHCR and captures the registry digest returned by Buildx. The workflow enables BuildKit SBOM and provenance generation, then creates a signed GitHub artifact attestation whose subject is the exact image repository and digest.

Before generating the release manifest, the workflow verifies the attestation against all of the following:

- the exact OCI image name and SHA-256 digest;
- the full source commit SHA associated with the version tag;
- the exact `refs/tags/vX.Y.Z` source ref; and
- `.github/workflows/release.yml` as the signer workflow.

The release manifest's `image.provenance` field contains the GitHub attestation URL, not merely the Actions run URL. The manifest also records the immutable `repository@sha256:...` reference and source commit. The workflow then pulls and exercises that exact digest with the Compose ingestion, authentication, idempotency replay/conflict, and restart checks before creating a draft release.

A successful image build or attestation does not approve a stable release. The draft remains subject to the local/self-hosted acceptance gates above, including the owner-workstation receipts. Do not create a version tag solely to test this path without explicit release-owner authorization.

## SDK package releases

SDK package publication is independent from Collector image publication and from a Stable product release. The root `release.yml` workflow publishes only the version-tagged Collector OCI image and creates a draft GitHub Release with its manifest; it does not publish npm, PyPI, or Go modules. The Web, Node.js, Python, and Go SDKs may be implementation-complete and conformance-verified while remaining unpublished. Each SDK registry publication requires its own explicit release decision, version/provenance checks, and package-specific workflow. A cross-SDK conformance report is not publication authorization.

## Linux workstation evidence runner

The `workstation-runner-image.yml` workflow publishes a multi-architecture Linux runner to GHCR from `Dockerfile.workstation`. The image contains a source-pinned repository snapshot and the complete test toolchain. The operator does not clone or mount the repository; the host needs Bash, curl, Docker Engine and a GitHub PAT. The launcher fetches one Bash entrypoint, authenticates to private GHCR using an ephemeral Docker config, and runs the image with the Docker socket. It executes Stages 0, 1 and 3, then uploads sanitized JSON receipts to a uniquely tagged **draft prerelease** and comments on Issue #31. A post-publish GitHub-hosted preflight runs the same no-checkout command and validates the upload path, but is not owner-hardware evidence. This evidence release is not a product release and does not bypass the normal stable-release gates.

The GHCR package remains private by default. The workstation launcher authenticates with a classic PAT carrying `read:packages` using a temporary Docker config; no public package-visibility change is required. Record the immutable `sha-<source-commit>` image tag or its digest when reproducing a run. The runner needs a classic GitHub PAT with `public_repo` (or `repo`) and `read:packages`; never store it in the image, repository, or evidence archive.

## Local/self-hosted release gates

A local/self-hosted release does not require a public domain, cloud account, paid host, public TLS ingress, or independent off-host backup. Before creating a stable tag or publishing a local/self-hosted release:

1. All source and exact-head CI gates pass.
2. Web SDK typecheck, tests, production build, and supported-browser checks pass.
3. Rust format, Clippy, tests, dependency audit, and release build pass.
4. Docker Compose builds and starts from a clean checkout with no paid dependency.
5. Local smoke verifies authentication, durable commit acknowledgement, idempotency, graceful restart, and SIGKILL recovery.
6. Tenant isolation regression verifies separate collector processes, volumes and credentials, cross-credential rejection, and fail-closed multi-token startup.
7. Backup/restore regression verifies checksum, clean restore, ownership, readiness, replay and conflict behavior.
8. The owner-workstation baseline, Compose smoke and three-trial benchmark receipts are attached and reviewed.
9. Documentation covers install, configuration, secrets, persistence, backup/restore, upgrades, security boundaries, troubleshooting, cleanup and rollback.

## External production profile

Public/LAN exposure is a separate operator deployment decision. It additionally requires real DNS and TLS verification, trusted ingress, independent encrypted backup/restore, target-hardware capacity trials against agreed SLO/RTO/RPO, runtime security review, on-call ownership, and a verified rollback drill. Do not claim external production readiness from local/CI evidence.

## Publish

After local/self-hosted gates pass, increment both package versions, update CHANGELOG, and create/push `vX.Y.Z`. The workflow validates tagged source and creates a **draft GitHub Release**; it does not publish publicly. The release owner reviews the local/self-hosted evidence record and scope, then may publish the draft. The workflow intentionally does not auto-increment versions or create tags.

## Stable-release boundary

A local/self-hosted stable release may be approved without a public domain or paid hosting once its local gates pass. Describe its supported scope accurately: one process/volume/credential per tenant, loopback-only default Compose binding, optional TLS/reverse-proxy profile, and OTLP protobuf/gRPC through the optional external OpenTelemetry Collector gateway. Never imply that local approval certifies a particular internet-facing deployment.

## Automated validation

Pull requests run release-manifest syntax and unit checks. Tag publication remains a separate gated workflow; a green PR check does not imply local workstation acceptance or external production approval.