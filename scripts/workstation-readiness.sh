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

# Docker Desktop's host-network mode is opt-in and is required because the
# runner must reach loopback-published Compose ports on the Mac host.
if [[ "$host_os" == "Darwin" ]]; then
  probe_name="resilient-delivery-host-network-probe-$$"
  cleanup_probe() { docker rm -f "$probe_name" >/dev/null 2>&1 || true; }
  trap cleanup_probe EXIT
  if ! docker run -d --name "$probe_name" --publish 127.0.0.1::8765 \
    --entrypoint python3 "$image" -m http.server 8765 --bind 0.0.0.0 >/dev/null; then
    echo "Could not start the Docker Desktop host-network probe." >&2
    exit 2
  fi
  probe_mapping="$(docker port "$probe_name" 8765/tcp 2>/dev/null | head -n 1)"
  probe_port="${probe_mapping##*:}"
  if [[ ! "$probe_port" =~ ^[0-9]+$ ]]; then
    echo "Could not determine the loopback port for the Docker Desktop network probe." >&2
    exit 2
  fi
  probe_ready=false
  for attempt in $(seq 1 30); do
    if curl --fail --silent "http://127.0.0.1:$probe_port/" >/dev/null; then
      probe_ready=true
      break
    fi
    sleep 1
  done
  if [[ "$probe_ready" != "true" ]] || ! docker run --rm --network host \
    --entrypoint python3 "$image" -c \
    "import urllib.request; urllib.request.urlopen('http://127.0.0.1:$probe_port/', timeout=5).read(1)" >/dev/null 2>&1; then
    echo "Docker Desktop host networking is required. Use Docker Desktop 4.34+ and enable Settings > Resources > Network > Enable host networking, then retry." >&2
    exit 2
  fi
  cleanup_probe
  trap - EXIT
fi

# Verify that the socket can also be mounted into the Linux runner container.
if ! docker run --rm --volume "$docker_socket:/var/run/docker.sock" \
  --env DOCKER_HOST=unix:///var/run/docker.sock --entrypoint docker "$image" info >/dev/null; then
  echo "The selected Docker socket cannot be mounted into the runner container." >&2
  exit 2
fi

docker run --rm --init --network host \
  --volume "$docker_socket:/var/run/docker.sock" \
  --env DOCKER_HOST=unix:///var/run/docker.sock \
  --env WORKSTATION_HOST_OS="$host_os" \
  --env WORKSTATION_HOST_ARCH="$(uname -m)" \
  --env GH_TOKEN \
  --env GITHUB_REPOSITORY="$repository" \
  --env WORKSTATION_RUNNER_IMAGE="$image" \
  --env WORKSTATION_UPLOAD="${WORKSTATION_UPLOAD:-1}" \
  --env WORKSTATION_EXECUTION_CONTEXT="${WORKSTATION_EXECUTION_CONTEXT:-owner workstation}" \
  --env WORKSTATION_ISSUE_NUMBER="${WORKSTATION_ISSUE_NUMBER:-31}" \
  --env WORKSTATION_CI_PREFLIGHT="${WORKSTATION_CI_PREFLIGHT:-0}" \
  "$image"
