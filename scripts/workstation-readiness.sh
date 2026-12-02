#!/usr/bin/env bash
# Host-side launcher: Docker is the only required host dependency.
set -Eeuo pipefail

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "This runner currently supports Linux hosts only." >&2
  exit 2
fi
command -v docker >/dev/null 2>&1 || { echo "Docker Engine is required; this script installs nothing." >&2; exit 2; }
docker info >/dev/null

if [[ -z "${GH_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then export GH_TOKEN="$GITHUB_TOKEN"; fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "Set GH_TOKEN (or GITHUB_TOKEN) with classic PAT scopes `public_repo` (or `repo`) and `read:packages`." >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
repository="${GITHUB_REPOSITORY:-mojtaba-arvin/resilient-delivery}"
image="${WORKSTATION_RUNNER_IMAGE:-ghcr.io/mojtaba-arvin/resilient-delivery-workstation:latest}"
evidence_dir="${WORKSTATION_EVIDENCE_DIR:-$root/workstation-evidence}"
mkdir -p "$evidence_dir"

# The same absolute checkout path is mounted into the runner. Compose bind mounts
# then resolve correctly through the host Docker daemon. No host toolchain is used.
# Authenticate to the private GHCR package without changing the user's existing
# Docker credential store. The temporary config is deleted immediately after pull.
github_user="${GITHUB_USERNAME:-${repository%%/*}}"
docker_config="$(mktemp -d)"
chmod 0700 "$docker_config"
cleanup_docker_config() { rm -rf "$docker_config"; }
trap cleanup_docker_config EXIT
printf '%s' "$GH_TOKEN" | DOCKER_CONFIG="$docker_config" docker login ghcr.io --username "$github_user" --password-stdin >/dev/null
DOCKER_CONFIG="$docker_config" docker pull "$image"
cleanup_docker_config
trap - EXIT

docker run --rm --init --network host \
  --user 0:0 \
  --volume /var/run/docker.sock:/var/run/docker.sock \
  --volume "$root:$root" \
  --volume "$evidence_dir:/evidence" \
  --workdir "$root" \
  --env GH_TOKEN \
  --env GITHUB_REPOSITORY="$repository" \
  --env WORKSPACE="$root" \
  --env WORKSTATION_EVIDENCE_DIR=/evidence \
  --env WORKSTATION_RUNNER_IMAGE="$image" \
  --env WORKSTATION_ISSUE_NUMBER="${WORKSTATION_ISSUE_NUMBER:-31}" \
  "$image"
