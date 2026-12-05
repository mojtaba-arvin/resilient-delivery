#!/usr/bin/env bash
# No repository checkout is required. This launcher only needs Bash, curl (to fetch it),
# Docker Engine, and a GitHub PAT supplied through GH_TOKEN.
set -Eeuo pipefail

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "This runner currently supports Linux hosts only." >&2
  exit 2
fi
command -v docker >/dev/null 2>&1 || { echo "Docker Engine is required; this script installs nothing." >&2; exit 2; }
command -v curl >/dev/null 2>&1 || { echo "curl is required only to fetch this launcher; no packages will be installed." >&2; exit 2; }
test -S /var/run/docker.sock || { echo "A local Docker Engine socket is required at /var/run/docker.sock." >&2; exit 2; }
export DOCKER_HOST=unix:///var/run/docker.sock
docker info >/dev/null

if [[ -z "${GH_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then export GH_TOKEN="$GITHUB_TOKEN"; fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "Set GH_TOKEN with classic PAT scopes public_repo (or repo) and read:packages." >&2
  exit 2
fi

repository="${GITHUB_REPOSITORY:-mojtaba-arvin/resilient-delivery}"
image="${WORKSTATION_RUNNER_IMAGE:-ghcr.io/mojtaba-arvin/resilient-delivery-workstation:latest}"
github_user="${GITHUB_USERNAME:-${repository%%/*}}"

docker_config="$(mktemp -d)"
chmod 0700 "$docker_config"
cleanup_docker_config() { rm -rf "$docker_config"; }
trap cleanup_docker_config EXIT

if [[ "${WORKSTATION_SKIP_PULL:-0}" != "1" ]]; then
  printf '%s' "$GH_TOKEN" | DOCKER_CONFIG="$docker_config" docker login ghcr.io --username "$github_user" --password-stdin >/dev/null
  DOCKER_CONFIG="$docker_config" docker pull "$image"
else
  docker image inspect "$image" >/dev/null
fi
cleanup_docker_config
trap - EXIT

docker run --rm --init --network host \
  --volume /var/run/docker.sock:/var/run/docker.sock \
  --env GH_TOKEN \
  --env GITHUB_REPOSITORY="$repository" \
  --env WORKSTATION_RUNNER_IMAGE="$image" \
  --env WORKSTATION_UPLOAD="${WORKSTATION_UPLOAD:-1}" \
  --env WORKSTATION_EXECUTION_CONTEXT="${WORKSTATION_EXECUTION_CONTEXT:-owner workstation}" \
  --env WORKSTATION_ISSUE_NUMBER="${WORKSTATION_ISSUE_NUMBER:-31}" \
  --env WORKSTATION_CI_PREFLIGHT="${WORKSTATION_CI_PREFLIGHT:-0}" \
  "$image"
