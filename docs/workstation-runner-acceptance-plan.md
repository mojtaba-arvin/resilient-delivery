# Optional Linux Workstation Runner — Operator Rehearsal Plan

## 1. Experiment identity

- Repository: `mojtaba-arvin/resilient-delivery`
- Experiment/suite: Linux workstation acceptance Stages 0, 1, and 3
- Tracking Issue: #31
- Target source branch: `main`
- Source SHA policy: full 40-character SHA embedded in the image and launcher URL
- Acceptance owner: repository maintainer/operator
- Canonical method: `.agents/skills/prebuilt-image-external-acceptance/SKILL.md`

## 2. Optional operator rehearsal — not a release gate

The 2026-12-25 maintainer decision recorded in [Issue #24](https://github.com/mojtaba-arvin/resilient-delivery/issues/24) makes protected-main exact-SHA final-image CI the canonical repository evidence for Stages 0, 1, and 3. Exact-head container integration CI covers Stage 2. Additional owner-workstation runs and receipts are optional and are not required to close the repository acceptance gates.

This document remains available for an operator who independently wants to rehearse the published image on a separate Linux host. Such a rehearsal can reveal host-specific Docker Engine, socket-permission, kernel, filesystem, network, or registry-authentication issues; it is supplementary and does not replace the canonical CI evidence.

- CI must execute the exact final image and the actual Stages 0/1/3; a source-only test or bounded toolchain-presence check is insufficient.
- A separate-host rehearsal does not establish public production readiness, internet ingress, independent off-host disaster recovery, a production SLO, or universal Linux distribution compatibility.

## 3. Host contract

- Supported OS: Linux only. Record distribution and kernel for each run; no macOS/Docker Desktop host support is in scope.
- Supported architecture: `linux/amd64` and `linux/arm64`.
- Docker Engine/CLI: the runner bundles Docker CLI 27; the minimum compatible host Engine version has not yet been proven and must be recorded from the external-host acceptance run. A working local Unix socket at `/var/run/docker.sock` and the host `docker` CLI are required.
- Bash: Bash 4 or later.
- Host-side utilities: `curl`, `bash`, and `docker`; no repository checkout, Node, pnpm, Rust/Cargo, GitHub CLI, Compose plugin, compiler, or package manager is required on the host.
- Network endpoints: `ghcr.io`, `raw.githubusercontent.com`, `api.github.com`, and GitHub release/API endpoints used for evidence publication.
- Required privilege: the invoking user must access the local Docker socket. Mounting that socket grants the runner control over the host Docker daemon; run only the reviewed, source-pinned project image.
- Docker socket mount: required by this experiment because Stages 0/1/3 build and orchestrate disposable project containers and Compose volumes. It is not a sandbox and must remain an explicit security boundary.

## 4. Image build contract

- Dockerfile: `Dockerfile.workstation`.
- Entrypoint: `/opt/resilient-delivery/scripts/workstation-readiness-runner.sh`.
- Embedded source identity: `WORKSTATION_SOURCE_COMMIT` and `org.opencontainers.image.revision`, both required to contain the exact full source SHA.
- Runtime toolchain: Node 22, pnpm 9.15.9, Rust 1.89.0, rustfmt, Clippy, cargo-audit, GitHub CLI, Docker CLI, Docker Compose, Python 3, and the repository's locked Node/Rust dependencies.
- Supported image platforms: `linux/amd64`, `linux/arm64`.
- Runtime package installation, source checkout, runner-image self-build, and unrelated secondary image pulls are forbidden. Building the collector image and starting the Compose services under test are intentional parts of the workstation experiment and must be identified as such.
- Base image references are currently tag-based (`docker:27-cli`, `node:22-bookworm-slim`). Before the next accepted image build, pin the resolved base-image digests and record them in the image lock.
- CI must execute the exact final image, not only its source tree or a bounded toolchain-presence check. The CI-only mode may disable external evidence upload, but must execute the actual Stages 0/1/3 experiment.

## 5. Immutable publication contract

- Registry/image: `ghcr.io/mojtaba-arvin/resilient-delivery-workstation` (private GHCR package).
- External run input: `ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:<64-hex-digest>`. Mutable tags, including `:latest` and `:sha-<commit>`, are discovery labels only and must be rejected by the external launcher.
- Image lock: publish a machine-readable lock containing schema version, source URL/SHA, image name/digest, base-image names/digests, build workflow run ID/URL, platforms, and SBOM/provenance references.
- SBOM and provenance/attestation: required for the accepted publication; verify their source SHA and image digest association.
- Package visibility: private. Pull permission (`read:packages`) is distinct from repository evidence-write permission.
- Current historical image (not eligible for the next owner acceptance): source `fbd9e045b40ba831a9978b7f9e83a0068df1bb42`, build run [#47774832099](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/47774832099), digest `sha256:6acb5564a6d61e61e3dfa87cadff483dd6e8971f36ffe6ee1fe24452883a4813`. This image predates the current `main` source and is recorded only as prior build evidence.
- Next accepted image: pending a successful, correlated build from the current protected `main` SHA after the Linux/Gateway dispatch workflow change is merged.

## 6. Host launcher contract

- Launcher: `scripts/workstation-readiness.sh`.
- Launcher URL: fetch the script from the exact reviewed source SHA, never from a moving branch.
- Required invocation: one copy/paste command that supplies the exact image digest and obtains credentials from a secure environment/secret manager or hidden `/dev/tty` prompt.
- Credential handling: use `docker login --password-stdin`; never put tokens in command arguments, URLs, shell history, image layers, receipts, or logs.
- Pull token: minimum `read:packages`. Evidence publication separately requires the minimum repository permission needed to create the draft evidence release and issue comment.
- Mutable image tags must be rejected before network operations.
- Use an ephemeral private Docker config; remove it on every exit path. Preserve the actual pull/run exit status and leave the caller's shell/SSH session intact.
- The launcher must fail closed for non-Linux hosts, unsupported architectures, missing Docker daemon/socket, invalid digest, missing credentials in non-interactive mode, login failure, and pull failure.

## 7. Runtime behavior

- Startup validates the embedded full source SHA, exact digest reference, expected platform, and required runtime configuration.
- Execute the actual Stage 0 source/toolchain baseline, Stage 1 Compose smoke and abrupt-stop recovery, and Stage 3 three-trial collector benchmark.
- Stage 2 tenant-isolation and backup/restore evidence remains a separate exact-head CI review and must be linked explicitly; it is not inferred from Stages 0/1/3.
- Emit timestamped progress to stdout/stderr while retaining sanitized logs and receipts.
- Use bounded readiness and experiment timeouts; terminate child processes and clean only the unique Compose project/volume created by this run.
- Return zero only when all required stages complete successfully; return nonzero for failed or incomplete stages and evidence-publication failures.
- Redact credentials, bearer tokens, private DSNs, environment dumps, and personal filesystem paths from all evidence.

## 8. Evidence contract

- Unique run ID: source SHA plus UTC timestamp and a collision-resistant suffix.
- Evidence directory: ignored `workstation-evidence/` on the host or a documented runner output directory.
- Required files: baseline receipt, Compose smoke receipt, benchmark receipt, sanitized stdout/stderr and service logs, `manifest.json`, and SHA-256 checksums for every payload.
- Manifest fields: status, source SHA, image digest, build run ID/URL, external run ID, UTC start/end, host OS/kernel/architecture, Docker version, executed stage/command IDs, exit codes, payload paths and hashes, and known limitations.
- Durable upload: unique source/run-specific draft prerelease with archive, manifest, and checksum asset; verify the uploaded asset names and sizes and read them back.
- Preserve failure evidence too. Do not report a successful external run if the tests pass but evidence publication or verification fails.
- Evidence must exclude tokens, credentials, bearer secrets, private DSNs, raw environment dumps, and personal paths.

## 9. CI validation matrix

| Check | Exact final image? | Exact source SHA? | Required result |
|---|---:|---:|---|
| Source tests | No | Yes | All selected exact-head suites pass |
| Image build | Yes | Yes | Multi-arch build succeeds from pinned base digests |
| Final-image runtime | Yes | Yes | Actual Stages 0/1/3 execute in CI-only mode |
| Embedded artifact checks | Yes | Yes | Entrypoint, toolchain, fixtures, source marker and dependencies are present |
| Launcher mock tests | n/a | Launcher SHA | Success/failure, empty token, no TTY, login/pull/run failure, cleanup, digest rejection, and exit semantics pass |
| SBOM/provenance | Published image | Yes | Artifacts identify the exact image digest and source SHA |
| Hosted no-checkout preflight | Yes | Yes | Supplemental only; never labeled owner-host acceptance |

## 10. Optional operator-rehearsal record

- Host identity label: pending operator run; use a non-sensitive label.
- OS/kernel/architecture: pending.
- Docker Engine version: pending.
- Image digest actually run: pending next accepted image publication.
- Start/end UTC: pending.
- Experiment status: optional; record incomplete if this additional operator rehearsal is not performed. Its absence does not block repository acceptance.
- Evidence Release/asset: pending.
- Manifest/checksum verification: pending.
- Remaining limitations: no macOS/Docker Desktop support; no public-production or independent off-host disaster-recovery claim.

## 11. Optional rehearsal completion checklist

This checklist applies only when an operator voluntarily performs the additional external-host rehearsal. Unchecked optional items do not block repository acceptance or release readiness; the canonical gates are exact-SHA final-image CI for Stages 0/1/3 and exact-head container integration CI for Stage 2.

- [ ] (Optional) The current-main image is published and pinned by digest for this operator rehearsal.
- [ ] (Optional) Base images are digest-pinned; image lock, SBOM, and provenance are published and verified.
- [ ] CI executes the exact final image and actual Stages 0/1/3 (this is the canonical repository acceptance gate, not an operator action).
- [ ] (Optional) The launcher rejects mutable tags and validates Linux host/platform prerequisites.
- [ ] (Optional) A separate Linux host pulls and runs the exact published digest.
- [ ] (Optional) Logs, exit status, receipts, manifest, and checksums are consistent.
- [ ] (Optional) The rehearsal evidence archive and manifest are uploaded and verified.
- [ ] (Optional rehearsal) Secrets and personal paths are absent from logs and evidence.
- [ ] (When a rehearsal is performed) CI proof and external-host proof are reported as separate evidence classes.
