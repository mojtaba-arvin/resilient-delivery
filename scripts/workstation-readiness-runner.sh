#!/usr/bin/env bash
set -Eeuo pipefail
umask 077

workspace="${WORKSPACE:-$PWD}"
evidence_dir="${WORKSTATION_EVIDENCE_DIR:-$workspace/workstation-evidence}"
repo="${GITHUB_REPOSITORY:-mojtaba-arvin/resilient-delivery}"
issue_number="${WORKSTATION_ISSUE_NUMBER:-31}"
image_ref="${WORKSTATION_RUNNER_IMAGE:-ghcr.io/mojtaba-arvin/resilient-delivery-workstation:latest}"
if [[ -z "${GH_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then export GH_TOKEN="$GITHUB_TOKEN"; fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "Set GH_TOKEN or GITHUB_TOKEN with classic PAT scope public_repo (or repo) for this public repository. No credential is stored in the image or evidence. No credential is stored in the image or evidence." >&2
  exit 2
fi
if [[ "$(uname -s)" != "Linux" ]]; then
  echo "This runner requires a Linux host with a local Docker Engine socket." >&2
  exit 2
fi
command -v docker >/dev/null
docker info >/dev/null
docker compose version >/dev/null
git -C "$workspace" rev-parse --is-inside-work-tree >/dev/null
if [[ "$(git -C "$workspace" remote get-url origin 2>/dev/null || true)" != *"$repo"* ]]; then
  echo "The mounted checkout origin must identify $repo." >&2
  exit 2
fi
if [[ -n "$(git -C "$workspace" status --porcelain --untracked-files=normal)" ]]; then
  echo "Worktree must be clean before collecting candidate evidence." >&2
  exit 2
fi

candidate_sha="$(git -C "$workspace" rev-parse HEAD)"
mkdir -p "$evidence_dir"
chmod 0700 "$evidence_dir"
export WORKSTATION_EVIDENCE_DIR="$evidence_dir"
export WORKSPACE="$workspace"
export GITHUB_REPOSITORY="$repo"
project=""
created_node_modules_link=false

cleanup_benchmark() {
  if [[ -n "$project" ]]; then
    docker compose --project-name "$project" down --volumes --remove-orphans >/dev/null 2>&1 || true
    project=""
  fi
  if [[ "$created_node_modules_link" == "true" ]]; then
    rm -f "$workspace/node_modules"
    created_node_modules_link=false
  fi
}

finish() {
  local exit_code="$1"
  trap - EXIT
  local generated_at tag archive release_url status runner_image_id runner_repo_digests
  runner_image_id="$(docker image inspect "$image_ref" --format "{{.Id}}" 2>/dev/null || echo unavailable)"
  runner_repo_digests="$(docker image inspect "$image_ref" --format "{{join .RepoDigests \",\"}}" 2>/dev/null || echo unavailable)"
  generated_at="$(date -u +%Y%m%dT%H%M%S%NZ)"
  status="passed"
  [[ "$exit_code" -eq 0 ]] || status="failed"
  cat > "$evidence_dir/README.txt" <<EOF
Resilient Delivery workstation evidence
Status: $status
Source commit: $candidate_sha
Runner image: $image_ref
Runner image ID: $runner_image_id
Runner repo digest(s): $runner_repo_digests
Generated at (UTC): $generated_at
Host: Linux (see workstation-baseline.json for kernel and architecture)

The archive contains sanitized JSON receipts only. It excludes shell traces,
environment dumps, bearer tokens, GitHub credentials, and command logs.
Stage 2 tenant-isolation and backup/restore regression evidence is provided
by exact-head GitHub Actions CI and must be reviewed separately.
These are workstation engineering results, not production SLO or capacity claims.
EOF
  if compgen -G "$evidence_dir/*.json" >/dev/null; then
    tag="workstation-evidence-${candidate_sha:0:12}-$generated_at"
    archive="/tmp/$tag.tar.gz"
    mapfile -t receipt_files < <(find "$evidence_dir" -maxdepth 1 -type f \( -name "*.json" -o -name "README.txt" \) -printf "%f\n" | sort)
    tar -C "$evidence_dir" -czf "$archive" "${receipt_files[@]}"
    sha256sum "$archive" > "$archive.sha256"
    if gh release create "$tag" "$archive#workstation-evidence.tar.gz" "$archive.sha256#workstation-evidence.tar.gz.sha256" \
      --draft --prerelease --target "$candidate_sha" \
      --title "Workstation evidence ${candidate_sha:0:12}" \
      --notes "Automated local Linux workstation receipts for commit $candidate_sha. This is a draft evidence release, not a product release."; then
      release_url="$(gh release view "$tag" --json url --jq .url)"
      gh api --method POST "repos/$repo/issues/$issue_number/comments" \
        -f body="Linux workstation evidence **$status** for commit $candidate_sha. Draft evidence release: $release_url. The attached archive contains the JSON receipts and sanitized host metadata. This does not replace exact-head CI evidence or optional external-production gates."
      printf '\nEvidence uploaded: %s\n' "$release_url"
    else
      echo "Could not publish evidence. Local JSON receipts remain in: $evidence_dir" >&2
      exit_code=1
    fi
    rm -f "$archive" "$archive.sha256"
  else
    echo "No JSON receipts were produced; nothing was uploaded." >&2
  fi
  exit "$exit_code"
}

on_exit() {
  local exit_code=$?
  cleanup_benchmark
  finish "$exit_code"
}
trap on_exit EXIT

if [[ -e "$workspace/node_modules" || -L "$workspace/node_modules" ]]; then
  echo "Remove the checkout's existing node_modules; this runner uses its image-baked dependency tree." >&2
  exit 2
fi
ln -s /opt/workstation-deps/node_modules "$workspace/node_modules"
created_node_modules_link=true

cd "$workspace"
printf 'Candidate: %s\nRunner image: %s\n' "$candidate_sha" "$image_ref"

# Stage 0: SDK, Rust, dependency audit and local collector image baseline.
node scripts/workstation-baseline.mjs --run --output="$evidence_dir/workstation-baseline.json"

# Stage 1: isolated Compose smoke, including abrupt-stop recovery.
smoke_token="$(openssl rand -hex 32)"
COLLECTOR_BEARER_TOKEN="$smoke_token" \
  node scripts/compose-smoke.mjs > "$evidence_dir/workstation-compose-smoke.json"
unset smoke_token

# Stage 3: dedicated disposable Compose collector and three measured trials.
project="resilient-benchmark-$(date +%s)-$$"
host_port="${COLLECTOR_HOST_PORT:-18080}"
export COLLECTOR_HOST_PORT="$host_port"
export COLLECTOR_DOMAIN="${COLLECTOR_DOMAIN:-localhost}"
export COLLECTOR_RATE_CAPACITY="${COLLECTOR_RATE_CAPACITY:-10000}"
export COLLECTOR_RATE_PER_SECOND="${COLLECTOR_RATE_PER_SECOND:-10000}"
export COLLECTOR_BEARER_TOKEN
COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"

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
[[ -n "$container_id" ]] || { echo "Could not identify benchmark collector." >&2; exit 1; }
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
echo "Workstation stages 0, 1 and 3 completed. Stage 2 is verified from exact-head CI."
