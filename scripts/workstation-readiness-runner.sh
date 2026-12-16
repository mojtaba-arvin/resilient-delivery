#!/usr/bin/env bash
set -Eeuo pipefail
umask 077

workspace="/opt/resilient-delivery"
evidence_dir="${WORKSTATION_EVIDENCE_DIR:-/tmp/workstation-evidence}"
repo="${GITHUB_REPOSITORY:-mojtaba-arvin/resilient-delivery}"
issue_number="${WORKSTATION_ISSUE_NUMBER:-31}"
image_ref="${WORKSTATION_RUNNER_IMAGE:-}"
if [[ -z "${GH_TOKEN:-}" && -n "${GITHUB_TOKEN:-}" ]]; then export GH_TOKEN="$GITHUB_TOKEN"; fi
if [[ -z "${GH_TOKEN:-}" ]]; then
  echo "The runner requires a GitHub token at runtime; no credential is stored in the image or evidence." >&2
  exit 2
fi
if [[ ! -d "$workspace" || ! -f "$workspace/compose.yaml" ]]; then
  echo "The image does not contain the expected repository snapshot." >&2
  exit 2
fi
candidate_sha="${WORKSTATION_SOURCE_COMMIT:-unknown}"
if [[ ! "$candidate_sha" =~ ^[0-9a-f]{40}$ ]]; then
  echo "The image must carry a full 40-character source commit." >&2
  exit 2
fi
if [[ ! "$image_ref" =~ ^ghcr\.io/mojtaba-arvin/resilient-delivery-workstation@sha256:[0-9a-f]{64}$ ]]; then
  echo "The runner itself requires an immutable GHCR sha256 image reference." >&2
  exit 2
fi
image_id="$(docker image inspect "$image_ref" --format '{{.Id}}')"
[[ "$image_id" =~ ^sha256:[0-9a-f]{64}$ ]] || {
  echo "Runner digest reference did not resolve to a local immutable image ID." >&2
  exit 2
}
image_source_sha="$(docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.revision" }}')"
[[ "$image_source_sha" == "$candidate_sha" ]] || {
  echo "Runner source SHA does not match the immutable image's OCI revision label." >&2
  exit 2
}
expected_source_sha="${WORKSTATION_EXPECTED_SOURCE_COMMIT:-}"
if [[ -n "$expected_source_sha" && "$candidate_sha" != "$expected_source_sha" ]]; then
  echo "Runner source SHA does not match the expected source SHA." >&2
  exit 2
fi
build_run_id="${WORKSTATION_BUILD_RUN_ID:-}"
build_run_attempt="${WORKSTATION_BUILD_RUN_ATTEMPT:-}"
build_run_url="${WORKSTATION_BUILD_RUN_URL:-}"
[[ "$build_run_id" =~ ^[0-9]+$ ]] || { echo "A numeric image build run ID is required." >&2; exit 2; }
[[ "$build_run_attempt" =~ ^[1-9][0-9]*$ ]] || { echo "A positive image build run attempt is required." >&2; exit 2; }
[[ "$build_run_url" == "https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/$build_run_id" ]] || {
  echo "The image build run URL does not match its run ID." >&2
  exit 2
}
image_build_run_id="$(docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-id" }}')"
image_build_run_attempt="$(docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-attempt" }}')"
image_build_run_url="$(docker image inspect "$image_ref" --format '{{ index .Config.Labels "org.opencontainers.image.build.run-url" }}')"
[[ "$build_run_id" == "$image_build_run_id" && "$build_run_attempt" == "$image_build_run_attempt" && "$build_run_url" == "$image_build_run_url" ]] || {
  echo "Runner build provenance labels do not match the supplied build metadata." >&2
  exit 2
}
mkdir -p "$evidence_dir"
chmod 0700 "$evidence_dir"
export WORKSTATION_EVIDENCE_DIR="$evidence_dir"
export WORKSPACE="$workspace"
export GITHUB_REPOSITORY="$repo"
project=""
run_started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
run_id="${WORKSTATION_RUN_ID:-$(date -u +%Y%m%dT%H%M%S%N)}"
current_stage=""
timings_file="$evidence_dir/stage-timings.tsv"
printf 'stage\tstarted_at\tended_at\tduration_ms\n' > "$timings_file"
record_stage_timing() {
  local stage="$1" started_ms="$2" ended_ms ended_at
  ended_ms="$(date +%s%3N)"
  ended_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf '%s\t%s\t%s\t%s\n' "$stage" "$stage_started_at" "$ended_at" "$((ended_ms - started_ms))" >> "$timings_file"
}

cleanup_benchmark() {
  if [[ -n "$project" ]]; then
    docker compose --project-name "$project" down --volumes --remove-orphans >/dev/null 2>&1 || true
    project=""
  fi
}

finish() {
  local exit_code="$1"
  trap - EXIT
  local generated_at tag archive release_url status runner_image_id runner_repo_digests run_ended_at execution_mode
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
Execution context: ${WORKSTATION_EXECUTION_CONTEXT:-owner Linux workstation}
Execution run ID: $run_id
Image build run ID: $build_run_id
Image build run attempt: $build_run_attempt
Image build run URL: $build_run_url
Host: Linux (see workstation-baseline.json for kernel and architecture)

The archive contains sanitized JSON receipts, a source/image-bound manifest, and checksums. It excludes shell traces,
environment dumps, bearer tokens, GitHub credentials, and command logs.
Stage 2 tenant-isolation and backup/restore regression evidence is provided
by exact-head GitHub Actions CI and must be reviewed separately.
These are workstation engineering results, not production SLO or capacity claims.
EOF
  run_ended_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  execution_mode="workstation-acceptance"
  if [[ "${WORKSTATION_CI_PREFLIGHT:-0}" == "1" ]]; then
    execution_mode="bounded-preflight"
  elif [[ "${WORKSTATION_EXECUTION_CONTEXT:-}" == "github-hosted-final-image-runtime-ci" ]]; then
    execution_mode="hosted-final-image-runtime-ci"
  fi
  if ! python3 "$workspace/scripts/workstation-evidence-manifest.py" \
      --evidence-dir "$evidence_dir" \
      --source-sha "$candidate_sha" \
      --image-ref "$image_ref" \
      --build-run-id "$build_run_id" \
      --build-run-attempt "$build_run_attempt" \
      --build-run-url "$build_run_url" \
      --run-id "$run_id" \
      --started-at "$run_started_at" \
      --ended-at "$run_ended_at" \
      --status "$status" \
      --exit-code "$exit_code" \
      --failed-stage "$current_stage" \
      --execution-mode "$execution_mode" \
      --execution-context "${WORKSTATION_EXECUTION_CONTEXT:-owner Linux workstation}"; then
    echo "Could not generate the checksummed evidence manifest." >&2
    exit_code=1
    status="failed"
  fi
  find "$evidence_dir" -maxdepth 1 -type f -exec chmod 0644 {} +
  if [[ "${WORKSTATION_UPLOAD:-1}" == "0" ]]; then
    echo "Evidence upload disabled; generated receipts, manifest, and checksums remain in $evidence_dir."
  elif compgen -G "$evidence_dir/*.json" >/dev/null; then
    tag="workstation-evidence-${candidate_sha:0:12}-$generated_at"
    archive="/tmp/$tag.tar.gz"
    mapfile -d "" -t receipt_files < <(find "$evidence_dir" -maxdepth 1 -type f -printf "%f\0" | sort -z)
    tar -C "$evidence_dir" -czf "$archive" "${receipt_files[@]}"
    sha256sum "$archive" > "$archive.sha256"
    if gh release create "$tag" "$archive#workstation-evidence.tar.gz" "$archive.sha256#workstation-evidence.tar.gz.sha256" \
      --repo "$repo" --draft --prerelease --target "$candidate_sha" \
      --title "Workstation evidence ${candidate_sha:0:12}" \
      --notes "Automated local Linux workstation receipts for commit $candidate_sha. This is a draft evidence release, not a product release."; then
      release_url="$(gh release view "$tag" --repo "$repo" --json url --jq .url)"
      gh api --method POST "repos/$repo/issues/$issue_number/comments" \
        -f body="Linux runner evidence **$status** for commit $candidate_sha (execution context: ${WORKSTATION_EXECUTION_CONTEXT:-owner workstation}). Draft evidence release: $release_url. The attached archive contains the JSON receipts and sanitized host metadata. GitHub-hosted preflight is not owner-hardware evidence. This does not replace exact-head CI evidence or optional external-production gates."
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

cd "$workspace"
printf 'Candidate: %s\nRunner image: %s\n' "$candidate_sha" "$image_ref"


# CI proves that the public no-checkout launcher can start the source-pinned
# image and reach the host Docker daemon. Full workstation acceptance remains
# an explicit operator action; running it inside every PR job duplicates the
# full toolchain build and benchmark, can starve concurrent PRs, and is not
# owner-hardware evidence.
if [[ "${WORKSTATION_CI_PREFLIGHT:-0}" == "1" ]]; then
  current_stage="preflight"
  docker info >/dev/null
  node --version
  pnpm --version
  rustc --version
  cargo --version
  cargo audit --version
  docker --version
  docker compose version
  gh --version
  test -d /opt/workstation-deps/node_modules/.pnpm
  test -d /usr/local/cargo/registry/src
  test -f "$workspace/compose.yaml"
  COLLECTOR_DOMAIN=localhost COLLECTOR_BEARER_TOKEN=ci-preflight-placeholder-token-0123456789 docker compose --file "$workspace/compose.yaml" config --quiet
  echo "Bounded launcher preflight passed; full Stages 0, 1 and 3 remain owner-workstation acceptance."
  current_stage=""
  exit 0
fi
# Stage 0: SDK, Rust, dependency audit and local collector image baseline.
current_stage="stage-0"
stage_started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
stage_started_ms="$(date +%s%3N)"
node scripts/workstation-baseline.mjs --run --output="$evidence_dir/workstation-baseline.json"
touch "$evidence_dir/stage-0.completed"
record_stage_timing stage-0 "$stage_started_ms"
current_stage=""

# Stage 1: isolated Compose smoke, including abrupt-stop recovery. Select an
# ephemeral free host port so unrelated services do not cause false failures.
current_stage="stage-1"
stage_started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
stage_started_ms="$(date +%s%3N)"
free_port() {
  python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1]); s.close()'
}
smoke_port="$(free_port)"
smoke_token="$(openssl rand -hex 32)"
COMPOSE_SMOKE_NO_BUILD=1 COLLECTOR_HOST_PORT="$smoke_port" COLLECTOR_BEARER_TOKEN="$smoke_token" \
  node scripts/compose-smoke.mjs > "$evidence_dir/workstation-compose-smoke.json"
touch "$evidence_dir/stage-1.completed"
record_stage_timing stage-1 "$stage_started_ms"
current_stage=""
unset smoke_token

# Stage 3: dedicated disposable Compose collector and three measured trials.
current_stage="stage-3"
stage_started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
stage_started_ms="$(date +%s%3N)"
project="resilient-benchmark-$(date +%s%N)"
host_port="${WORKSTATION_BENCHMARK_HOST_PORT:-$(free_port)}"
export COLLECTOR_HOST_PORT="$host_port"
export COLLECTOR_DOMAIN="${COLLECTOR_DOMAIN:-localhost}"
export COLLECTOR_RATE_CAPACITY="${COLLECTOR_RATE_CAPACITY:-10000}"
export COLLECTOR_RATE_PER_SECOND="${COLLECTOR_RATE_PER_SECOND:-10000}"
export COLLECTOR_BEARER_TOKEN
COLLECTOR_BEARER_TOKEN="$(openssl rand -hex 32)"

docker compose --project-name "$project" up --no-build -d collector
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

touch "$evidence_dir/stage-3.completed"
record_stage_timing stage-3 "$stage_started_ms"
cleanup_benchmark
current_stage=""
echo "Workstation stages 0, 1 and 3 completed. Stage 2 is verified from exact-head CI."
