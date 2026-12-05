# Experimental macOS workstation evidence runner

The workstation runner uses a Linux container image to keep Node, pnpm, Rust/Cargo, the Docker CLI/Compose plugin, and the evidence tooling out of the host installation. The host launcher requires Bash, curl, Docker Desktop, and a GitHub token. It does not require a repository clone.

## Target macOS environment

- Intel Macs use the published `linux/amd64` image; Apple Silicon Macs use `linux/arm64`.
- Use Docker Desktop 4.34 or newer and enable **Settings → Resources → Network → Enable host networking**. The runner must reach loopback-published Compose ports from inside its container.
- Start Docker Desktop and select a local Docker context whose endpoint is a Unix socket. The launcher resolves the active context and mounts that socket at `/var/run/docker.sock` inside the runner. Remote TCP and SSH Docker contexts are rejected.
- The launcher verifies that the socket can be mounted into the Linux runner and performs a temporary host-loopback connectivity probe before starting the evidence stages. A failed probe is a hard failure, not a skipped test.
- Docker socket access grants control of the Docker daemon and can effectively grant host-level access. The runner is not a security sandbox; use it only on a trusted workstation.

## Build the immutable candidate image without a checkout

From any directory, dispatch the multi-architecture image workflow against this PR branch:

```sh
gh workflow run workstation-runner-image.yml \\
  --repo mojtaba-arvin/resilient-delivery \\
  --ref feat/issue-93-macos-workstation-runner-current-main
```

Wait for that run to succeed, then use its exact `head_sha` as `SOURCE_SHA` below. The published image tag is `ghcr.io/mojtaba-arvin/resilient-delivery-workstation:sha-$SOURCE_SHA`. This dispatch does not publish `latest`.

## No-checkout invocation

Use an immutable runner image tag built from the same source commit as the launcher. For this draft PR, first dispatch the image workflow from the PR branch; non-main dispatches publish only `sha-<commit>` and never move `latest`:

```sh
export SOURCE_SHA="REPLACE_WITH_EXACT_40_CHARACTER_WORKFLOW_HEAD_SHA"
export GH_TOKEN
export WORKSTATION_RUNNER_IMAGE="ghcr.io/mojtaba-arvin/resilient-delivery-workstation:sha-$SOURCE_SHA"
export WORKSTATION_ISSUE_NUMBER=93
export WORKSTATION_EXECUTION_CONTEXT="macOS Docker Desktop owner workstation"
curl -fsSL "https://raw.githubusercontent.com/mojtaba-arvin/resilient-delivery/$SOURCE_SHA/scripts/workstation-readiness.sh" | bash
```

Set `GH_TOKEN` to a classic GitHub PAT with `public_repo` (or `repo` for a private repository) and `read:packages`. The default upload path also creates a draft evidence release and comments on the selected issue, so the token must be allowed to create releases and issue comments. Use `WORKSTATION_UPLOAD=0` for a local-only rehearsal that does not publish evidence.

The launcher resolves the active Docker context endpoint automatically. To override it, set `DOCKER_HOST` to a local Unix socket URI, for example `unix://$HOME/.docker/run/docker.sock`. Do not use a remote TCP endpoint.

## What is and is not proven

The host-network probe proves that the Linux runner can reach a temporary loopback-published container through Docker Desktop's host-network mode. The normal runner stages then capture the baseline, Compose smoke, and benchmark receipts. These are local engineering measurements, not a capacity SLO.

A Linux GitHub Actions run validates launcher syntax and mocked Docker-context resolution only; it does not prove that Docker Desktop networking works on a Mac. Keep Issue #93 open until the exact command has been exercised on both an Intel Mac and an Apple Silicon Mac, with sanitized receipts tied to the source SHA and immutable image tag. Do not mark Issue #31's Linux reference acceptance complete from this macOS work.
