#!/usr/bin/env bash
set -Eeuo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

require_command() {
  command -v "$1" >/dev/null 2>&1 || {
    printf 'Missing required command: %s\n' "$1" >&2
    exit 2
  }
}

for command_name in git node pnpm rustc cargo docker openssl curl; do
  require_command "$command_name"
done
docker compose version >/dev/null

if [[ -n "$(git status --porcelain --untracked-files=normal)" ]]; then
  echo "Worktree must be clean before collecting candidate evidence." >&2
  exit 2
fi

candidate_sha="$(git rev-parse HEAD)"
evidence_dir="${WORKSTATION_EVIDENCE_DIR:-$root/workstation-evidence}"
mkdir -p "$evidence_dir"

printf 'Candidate: %s\nEvidence directory: %s\n' "$candidate_sha" "$evidence_dir"

# Stage 0: exact-SHA toolchain, SDK, Rust and local image baseline.
node scripts/workstation-baseline.mjs --run --output="$evidence_dir/workstation-baseline.json"

# Stage 1: isolated Compose smoke, including graceful restart and SIGKILL recovery.
smoke_token="$(openssl rand -hex 32)"
COLLECTOR_BEARER_TOKEN="$smoke_token" \
  node scripts/compose-smoke.mjs > "$evidence_dir/workstation-compose-smoke.json"
unset smoke_token

# Stage 3: dedicated disposable Compose collector and three measured trials.
project="resilient-benchmark-$$"
host_port="${COLLECTOR_HOST_PORT:-18080}"
export COLLECTOR_HOST_PORT="$host_port"
export COLLECTOR_DOMAIN="${COLLECTOR_DOMAIN:-localhost}"
export COLLECTOR_RATE_CAPACITY="${COLLECTOR_RATE_CAPACITY:-10000}"
export COLLECTOR_RATE_PER_SECOND="${COLLECTOR_RATE_PER_SECOND:-10000}"
export COLLECTOR_BEARER_TOKEN
COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"

cleanup_benchmark() {
  docker compose --project-name "$project" down --volumes --remove-orphans >/dev/null 2>&1 || true
}
trap cleanup_benchmark EXIT

docker compose --project-name "$project" up --build -d collector

healthy=false
for attempt in $(seq 1 60); do
  if curl --fail --silent "http://127.0.0.1:$host_port/healthz" >/dev/null; then
    healthy=true
    break
  fi
  sleep 1
done
if [[ "$healthy" != "true" ]]; then
  docker compose --project-name "$project" logs --no-color collector >&2 || true
  echo "Benchmark collector did not become healthy within 60 seconds." >&2
  exit 1
fi

container_id="$(docker compose --project-name "$project" ps -q collector)"
if [[ -z "$container_id" ]]; then
  echo "Could not identify the dedicated benchmark collector container." >&2
  exit 1
fi
image_id="$(docker inspect --format '{{.Image}}' "$container_id")"

COLLECTOR_DATABASE_PATH=/data/collector.duckdb \
COLLECTOR_IMAGE_ID="$image_id" \
GITHUB_SHA="$candidate_sha" \
  node scripts/benchmark-collector.mjs \
    --url="http://127.0.0.1:$host_port/v1/telemetry/batches" \
    --container="$container_id" \
    --requests=100 --concurrency=8 --warmup=20 --trials=3 --pause-ms=5000 \
    > "$evidence_dir/workstation-benchmark.json"

cleanup_benchmark
trap - EXIT

cat <<EOF
Workstation evidence collection completed.

Candidate SHA: $candidate_sha
Evidence:
  $evidence_dir/workstation-baseline.json
  $evidence_dir/workstation-compose-smoke.json
  $evidence_dir/workstation-benchmark.json

The benchmark Compose project and its disposable volume were removed.
Tenant-isolation and backup/restore regression evidence must be reviewed from the exact-head CI run linked in Issue #31.
Do not commit credentials or environment files. Review JSON receipts for personal host details before sharing.
EOF
