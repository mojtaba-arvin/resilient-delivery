#!/usr/bin/env bash
# No repository checkout is required. This launcher only needs Bash, curl (to fetch it),
# Docker Engine, and a GitHub PAT supplied through GH_TOKEN.
set -Eeuo pipefail

host_os="$(uname -s)"
case "$host_os" in
  Linux|Darwin) ;;
  *)
    echo "Supported hosts are Linux and macOS with a local Docker Engine." >&2
    exit 2
    ;;
esac
command -v docker >/dev/null 2>&1 || { echo "Docker Engine is required; this script installs nothing." >&2; exit 2; }
command -v curl >/dev/null 2>&1 || { echo "curl is required only to fetch this launcher; no packages will be installed." >&2; exit 2; }

# Resolve the active local Docker context to a host Unix socket. A Docker Desktop
# context on macOS commonly uses ~/.docker/run/docker.sock rather than /var/run.
if [[ -n "${DOCKER_HOST:-}" ]]; then
  docker_endpoint="$DOCKER_HOST"
else
  docker_context="${DOCKER_CONTEXT:-$(docker context show)}"
  docker_endpoint="$(docker context inspect --format '{{ .Endpoints.docker.Host }}' "$docker_context")"
fi
case "$docker_endpoint" in
  unix://*) docker_socket="${docker_endpoint#unix://}" ;;
  *)
    echo "A local Unix-socket Docker endpoint is required; remote TCP/SSH contexts are not supported by this runner." >&2
    exit 2
    ;;
esac
test -S "$docker_socket" || {
  echo "Docker socket not found at '$docker_socket'. Start Docker Desktop/Engine, select a local context, or set DOCKER_HOST to its Unix socket endpoint." >&2
  exit 2
}
unset DOCKER_CONTEXT
export DOCKER_HOST="$docker_endpoint"
docker info >/dev/null || {
  echo "Docker Engine is not reachable through '$docker_endpoint'." >&2
  exit 2
}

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

# Verify that the socket can also be mounted into the Linux runner container.
if ! docker run --rm --volume "$docker_socket:/var/run/docker.sock" \
  --env DOCKER_HOST=unix:///var/run/docker.sock --entrypoint docker "$image" info >/dev/null; then
  echo "The selected Docker socket cannot be mounted into the runner container." >&2
  exit 2
fi

docker run --rm --init --network host \
  --volume "$docker_socket:/var/run/docker.sock" \
  --env DOCKER_HOST=unix:///var/run/docker.sock \
  --env GH_TOKEN \
  --env GITHUB_REPOSITORY="$repository" \
  --env WORKSTATION_RUNNER_IMAGE="$image" \
  --env WORKSTATION_UPLOAD="${WORKSTATION_UPLOAD:-1}" \
  --env WORKSTATION_EXECUTION_CONTEXT="${WORKSTATION_EXECUTION_CONTEXT:-owner workstation}" \
  --env WORKSTATION_ISSUE_NUMBER="${WORKSTATION_ISSUE_NUMBER:-31}" \
  "$image"
