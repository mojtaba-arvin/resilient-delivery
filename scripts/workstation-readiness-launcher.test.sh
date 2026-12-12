#!/usr/bin/env bash
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
launcher="$root/scripts/workstation-readiness.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
python3 - "$tmp/docker.sock" <<'PY'
import socket, sys
sock = socket.socket(socket.AF_UNIX)
sock.bind(sys.argv[1])
sock.close()
PY

image="ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
source_sha="7d0e7fcc736989a4a7f2a11fee3b8a8f81c046d7"
token="launcher-test-token-never-log-this"

cat > "$tmp/bin/uname" <<'MOCK'
#!/usr/bin/env bash
case "$1" in
  -s) printf 'Linux\n' ;;
  -m) printf 'x86_64\n' ;;
  *) exit 2 ;;
esac
MOCK

cat > "$tmp/bin/docker" <<'MOCK'
#!/usr/bin/env bash
set -Eeuo pipefail
printf '%q ' "$@" >> "$DOCKER_CALLS"
printf '\n' >> "$DOCKER_CALLS"
case "$1" in
  info) [[ "${FAIL_STAGE:-}" != "info" ]] || exit 30; exit 0 ;;
  login)
    printf '%s' "$DOCKER_CONFIG" > "$DOCKER_CONFIG_PATH_FILE"
    received="$(cat)"
    [[ "$received" == "$EXPECTED_TOKEN" ]] || exit 92
    [[ "${FAIL_STAGE:-}" != "login" ]] || exit 31
    exit 0
    ;;
  pull)
    [[ "$2" == "$EXPECTED_IMAGE_REF" ]] || exit 93
    [[ "${FAIL_STAGE:-}" != "pull" ]] || exit 32
    exit 0
    ;;
  image)
    [[ "$2" == "inspect" ]] || exit 94
    case "$5" in
      *Id*) if [[ "${MISMATCH_IMAGE_ID:-0}" == "1" ]]; then printf 'not-an-image-id\n'; else printf 'sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n'; fi ;;
      *Architecture*) if [[ "${MISMATCH_PLATFORM:-0}" == "1" ]]; then printf 'linux/arm64\n'; else printf 'linux/amd64\n'; fi ;;
      *org.opencontainers.image.revision*) if [[ "${MISMATCH_SOURCE_SHA:-0}" == "1" ]]; then printf 'unknown\n'; else printf '%s\n' "$EXPECTED_SOURCE_SHA"; fi ;;
      *org.opencontainers.image.build.run-id*) if [[ "${MISMATCH_BUILD_RUN_ID:-0}" == "1" ]]; then printf 'unknown\n'; else printf '%s\n' "$EXPECTED_BUILD_RUN_ID"; fi ;;
      *org.opencontainers.image.build.run-attempt*) if [[ "${MISMATCH_BUILD_RUN_ATTEMPT:-0}" == "1" ]]; then printf 'unknown\n'; else printf '%s\n' "$EXPECTED_BUILD_RUN_ATTEMPT"; fi ;;
      *org.opencontainers.image.build.run-url*) if [[ "${MISMATCH_BUILD_RUN_URL:-0}" == "1" ]]; then printf 'https://example.com/run\n'; else printf '%s\n' "$EXPECTED_BUILD_RUN_URL"; fi ;;
      *) exit 95 ;;
    esac
    ;;
  run)
    [[ "${FAIL_STAGE:-}" != "run" ]] || exit "${RUN_EXIT_CODE:-23}"
    [[ " $* " == *" --pull=never "* ]] || exit 96
    [[ " $* " == *" $EXPECTED_IMAGE_REF "* ]] || exit 97
    exit 0
    ;;
  logout) exit 0 ;;
  *) exit 98 ;;
esac
MOCK
chmod +x "$tmp/bin/uname" "$tmp/bin/docker"

export PATH="$tmp/bin:$PATH"
export DOCKER_CALLS="$tmp/docker-calls.log"
export DOCKER_CONFIG_PATH_FILE="$tmp/docker-config-path"
export EXPECTED_TOKEN="$token"
export EXPECTED_IMAGE_REF="$image"
export EXPECTED_SOURCE_SHA="$source_sha"
export EXPECTED_BUILD_RUN_ID="12345678"
export EXPECTED_BUILD_RUN_ATTEMPT="2"
export EXPECTED_BUILD_RUN_URL="https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/12345678"
export WORKSTATION_EXPECTED_SOURCE_COMMIT="$source_sha"
export WORKSTATION_DOCKER_SOCKET="$tmp/docker.sock"
export GH_TOKEN="$token"
: > "$DOCKER_CALLS"

expect_failure_without_docker() {
  local label="$1"
  shift
  : > "$DOCKER_CALLS"
  if "$@" >/dev/null 2>&1; then
    printf 'Expected failure: %s\n' "$label" >&2
    exit 1
  fi
  [[ ! -s "$DOCKER_CALLS" ]] || {
    printf 'Docker was called before argument validation: %s\n' "$label" >&2
    exit 1
  }
}

expect_failure_without_docker "missing digest" bash "$launcher"
expect_failure_without_docker "mutable tag" bash "$launcher" ghcr.io/mojtaba-arvin/resilient-delivery-workstation:latest
expect_failure_without_docker "wrong repository" bash "$launcher" ghcr.io/other/image@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
expect_failure_without_docker "malformed digest" bash "$launcher" ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:abcd

: > "$DOCKER_CALLS"
if setsid env -u GH_TOKEN -u GITHUB_TOKEN PATH="$PATH" DOCKER_CALLS="$DOCKER_CALLS" DOCKER_CONFIG_PATH_FILE="$DOCKER_CONFIG_PATH_FILE" EXPECTED_TOKEN="$token" EXPECTED_IMAGE_REF="$image" EXPECTED_SOURCE_SHA="$source_sha" WORKSTATION_DOCKER_SOCKET="$WORKSTATION_DOCKER_SOCKET" bash "$launcher" "$image" </dev/null >/dev/null 2>&1; then
  echo "Missing non-interactive credentials unexpectedly succeeded." >&2
  exit 1
fi
! grep -q '^login ' "$DOCKER_CALLS" || {
  echo "Docker login was attempted without credentials." >&2
  exit 1
}

for stage in login pull; do
  : > "$DOCKER_CALLS"
  if FAIL_STAGE="$stage" bash "$launcher" "$image" >/dev/null 2>&1; then
    printf 'Expected %s failure.\n' "$stage" >&2
    exit 1
  fi
  config_path="$(cat "$DOCKER_CONFIG_PATH_FILE")"
  [[ -n "$config_path" && ! -e "$config_path" ]] || {
    printf 'Temporary Docker config was not removed after %s failure.\n' "$stage" >&2
    exit 1
  }
done

for mismatch in MISMATCH_IMAGE_ID MISMATCH_PLATFORM MISMATCH_SOURCE_SHA MISMATCH_BUILD_RUN_ID MISMATCH_BUILD_RUN_ATTEMPT MISMATCH_BUILD_RUN_URL; do
  : > "$DOCKER_CALLS"
  if env "$mismatch=1" bash "$launcher" "$image" >/dev/null 2>&1; then
    printf 'Expected fail-closed image inspection for %s.\n' "$mismatch" >&2
    exit 1
  fi
  ! grep -q '^run ' "$DOCKER_CALLS" || {
    printf 'Runner started despite image inspection mismatch: %s\n' "$mismatch" >&2
    exit 1
  }
  config_path="$(cat "$DOCKER_CONFIG_PATH_FILE")"
  [[ -n "$config_path" && ! -e "$config_path" ]] || {
    printf 'Temporary Docker config was not removed after %s.\n' "$mismatch" >&2
    exit 1
  }
done

: > "$DOCKER_CALLS"
if WORKSTATION_EXPECTED_SOURCE_COMMIT=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bash "$launcher" "$image" >/dev/null 2>&1; then
  echo "Image from an unexpected source commit was accepted." >&2
  exit 1
fi
! grep -q '^run ' "$DOCKER_CALLS" || { echo "Runner started with an unexpected source SHA." >&2; exit 1; }

: > "$DOCKER_CALLS"
if FAIL_STAGE=info bash "$launcher" "$image" >/dev/null 2>&1; then
  echo "Unreachable Docker daemon unexpectedly succeeded." >&2
  exit 1
fi
! grep -q '^login ' "$DOCKER_CALLS" || {
  echo "Registry authentication was attempted before daemon readiness." >&2
  exit 1
}

: > "$DOCKER_CALLS"
bash "$launcher" "$image" >/dev/null
grep -Fq "pull $image" "$DOCKER_CALLS"
grep -Fq -- "--pull=never" "$DOCKER_CALLS"
grep -Fq "$source_sha" "$DOCKER_CALLS"
grep -Fq "WORKSTATION_EXPECTED_SOURCE_COMMIT=$source_sha" "$DOCKER_CALLS"
grep -Fq "WORKSTATION_BUILD_RUN_ID=12345678" "$DOCKER_CALLS"
grep -Fq "WORKSTATION_BUILD_RUN_ATTEMPT=2" "$DOCKER_CALLS"
grep -Fq "WORKSTATION_BUILD_RUN_URL=https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/12345678" "$DOCKER_CALLS"
! grep -Fq "$token" "$DOCKER_CALLS" || {
  echo "Token leaked into Docker CLI arguments/logs." >&2
  exit 1
}
config_path="$(cat "$DOCKER_CONFIG_PATH_FILE")"
[[ -n "$config_path" && ! -e "$config_path" ]] || {
  echo "Temporary Docker config was not removed after success." >&2
  exit 1
}

: > "$DOCKER_CALLS"
if RUN_EXIT_CODE=23 FAIL_STAGE=run bash "$launcher" "$image" >/dev/null 2>&1; then
  echo "Runner exit failure was not propagated." >&2
  exit 1
else
  status=$?
  [[ "$status" -eq 23 ]] || {
    printf 'Expected runner exit 23, got %s.\n' "$status" >&2
    exit 1
  }
fi

echo "Digest-pinned workstation launcher tests passed."
