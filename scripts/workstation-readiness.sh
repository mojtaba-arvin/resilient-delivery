#!/usr/bin/env bash
# Pull and run the reviewed Linux workstation runner by immutable GHCR digest.
set -Eeuo pipefail

fail() {
  printf 'ERROR: %s\n' "$1" >&2
  exit 2
}

if [[ "$#" -ne 1 ]]; then
  fail "Usage: $0 ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:<64-hex-digest>"
fi

image_ref="$1"
if [[ ! "$image_ref" =~ ^ghcr\.io/mojtaba-arvin/resilient-delivery-workstation@sha256:[0-9a-f]{64}$ ]]; then
  fail "Image must be the exact resilient-delivery-workstation GHCR image pinned by a lowercase sha256 digest; mutable tags are rejected."
fi

host_os="$(uname -s)"
[[ "$host_os" == "Linux" ]] || fail "This runner currently supports Linux hosts only."

host_arch="$(uname -m)"
case "$host_arch" in
  x86_64|amd64) expected_arch="amd64" ;;
  aarch64|arm64) expected_arch="arm64" ;;
  *) fail "Unsupported Linux architecture: $host_arch (supported: x86_64/amd64, aarch64/arm64)." ;;
esac

command -v docker >/dev/null 2>&1 || fail "Docker Engine CLI is required; this script installs nothing."
docker_socket="${WORKSTATION_DOCKER_SOCKET:-/var/run/docker.sock}"
[[ -S "$docker_socket" ]] || fail "A local Docker Engine Unix socket is required at $docker_socket."
export DOCKER_HOST="unix://$docker_socket"
docker info >/dev/null || fail "Docker Engine is not reachable through $docker_socket."

if [[ -z "${GH_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then
  GH_TOKEN="$GITHUB_TOKEN"
  export GH_TOKEN
fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  [[ -r /dev/tty ]] || fail "No GH_TOKEN is set and no interactive terminal is available. Inject a token securely with read:packages and repository release/issue write permission."
  printf 'GitHub token (input hidden): ' >/dev/tty
  if ! IFS= read -r -s GH_TOKEN </dev/tty; then
    printf '\n' >/dev/tty
    fail "Could not read the GitHub token from the terminal."
  fi
  printf '\n' >/dev/tty
  [[ -n "$GH_TOKEN" ]] || fail "The GitHub token must not be empty."
  export GH_TOKEN
fi

repository="mojtaba-arvin/resilient-delivery"
github_user="${GITHUB_USERNAME:-mojtaba-arvin}"
docker_config="$(mktemp -d)"
chmod 0700 "$docker_config"

cleanup() {
  local status="$?"
  trap - EXIT
  if [[ -n "${docker_config:-}" && -d "$docker_config" ]]; then
    DOCKER_CONFIG="$docker_config" docker logout ghcr.io >/dev/null 2>&1 || true
    rm -rf "$docker_config"
  fi
  unset GH_TOKEN
  exit "$status"
}
trap cleanup EXIT

printf '%s' "$GH_TOKEN" | DOCKER_CONFIG="$docker_config" docker login ghcr.io --username "$github_user" --password-stdin >/dev/null
DOCKER_CONFIG="$docker_config" docker pull "$image_ref"

repo_digests="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{range .RepoDigests}}{{println .}}{{end}}')"
grep -Fqx "$image_ref" <<<"$repo_digests" || fail "Pulled image does not report the requested immutable repository digest."

image_platform="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{.Os}}/{{.Architecture}}')"
[[ "$image_platform" == "linux/$expected_arch" ]] || fail "Image platform $image_platform does not match this host (linux/$expected_arch)."

source_sha="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.revision" }}')"
[[ "$source_sha" =~ ^[0-9a-f]{40}$ ]] || fail "Image is missing a valid full source-commit OCI revision label."
expected_source_sha="${WORKSTATION_EXPECTED_SOURCE_COMMIT:-}"
if [[ -n "$expected_source_sha" && "$source_sha" != "$expected_source_sha" ]]; then
  fail "Image source SHA $source_sha does not match expected source SHA $expected_source_sha."
fi

build_run_id="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-id" }}')"
[[ "$build_run_id" =~ ^[0-9]+$ ]] || fail "Image is missing a valid GitHub Actions build run ID label."
build_run_attempt="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-attempt" }}')"
[[ "$build_run_attempt" =~ ^[1-9][0-9]*$ ]] || fail "Image is missing a valid GitHub Actions build run attempt label."
build_run_url="$(DOCKER_CONFIG="$docker_config" docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-url" }}')"
[[ "$build_run_url" =~ ^https://github\.com/mojtaba-arvin/resilient-delivery/actions/runs/[0-9]+$ ]] || fail "Image is missing a valid source build workflow URL label."
printf 'Starting workstation runner\n  Source: %s\n  Image:  %s\n  Host:   linux/%s\n' "$source_sha" "$image_ref" "$expected_arch"

DOCKER_CONFIG="$docker_config" docker run --pull=never --rm --init --network host \
  --volume "$docker_socket:/var/run/docker.sock" \
  --env GH_TOKEN \
  --env GITHUB_REPOSITORY="$repository" \
  --env WORKSTATION_RUNNER_IMAGE="$image_ref" \
  --env WORKSTATION_SOURCE_COMMIT="$source_sha" \
  --env WORKSTATION_EXPECTED_SOURCE_COMMIT="$expected_source_sha" \
  --env WORKSTATION_BUILD_RUN_ID="$build_run_id" \
  --env WORKSTATION_BUILD_RUN_ATTEMPT="$build_run_attempt" \
  --env WORKSTATION_BUILD_RUN_URL="$build_run_url" \
  --env WORKSTATION_UPLOAD="${WORKSTATION_UPLOAD:-1}" \
  --env WORKSTATION_EXECUTION_CONTEXT="${WORKSTATION_EXECUTION_CONTEXT:-owner Linux workstation}" \
  --env WORKSTATION_ISSUE_NUMBER="${WORKSTATION_ISSUE_NUMBER:-31}" \
  --env WORKSTATION_CI_PREFLIGHT="${WORKSTATION_CI_PREFLIGHT:-0}" \
  "$image_ref"
