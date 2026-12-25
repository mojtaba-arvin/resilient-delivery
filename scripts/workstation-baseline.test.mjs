import test from "node:test";
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { collectorArtifactInstallCommands, collectorBaselineCommands, collectorComposeBuildEnvironment, collectorImageBuildArgs, isCleanWorktree, parseArgs, summarizeCommand } from "./workstation-baseline.mjs";

test("defaults to metadata-only without inventing a source or output path", () => {
  assert.deepEqual(parseArgs([]), { runChecks: false, outputPath: "workstation-baseline.json" });
});

test("enables full checks and accepts an explicit output path", () => {
  assert.deepEqual(parseArgs(["--run", "--output=artifacts/baseline.json"]), { runChecks: true, outputPath: "artifacts/baseline.json" });
});

test("summarizes command results without retaining raw error output", () => {
  assert.deepEqual(summarizeCommand("pnpm test", { code: 2, stdout: "", duration_ms: 123 }), {
    command: "pnpm test", exit_code: 2, duration_ms: 123,
  });
});

test("bounds captured version output", () => {
  const summary = summarizeCommand("node --version", { code: 0, stdout: "v22.1.0\n", duration_ms: 4 });
  assert.equal(summary.output, "v22.1.0");
});

test("marks a worktree clean only when git status succeeds and reports no changes", () => {
  assert.equal(isCleanWorktree({ code: 0, stdout: "" }), true);
  assert.equal(isCleanWorktree({ code: 0, stdout: "\n" }), true);
  assert.equal(isCleanWorktree({ code: 0, stdout: " M README.md\n" }), false);
  assert.equal(isCleanWorktree({ code: 128, stdout: "" }), false);
});


test("workstation image publish scope includes the image recipe and baked runtime dependency closure", async () => {
  const workflow = await readFile(new URL("../.github/workflows/workstation-runner-image.yml", import.meta.url), "utf8");
  const bakedInputs = [
    "Dockerfile.workstation",
    "Dockerfile",
    "Dockerfile.dashboard",
    ".dockerignore",
    "compose.yaml",
    "Caddyfile",
    "otel-collector-config.yaml",
    "config/**",
    "package.json",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    ".npmrc",
    "tsconfig.json",
    ".cargo/**",
    "rust-toolchain.toml",
    "sdk-web/**",
    "collector/**",
    "scripts/workstation-readiness-runner.sh",
    "scripts/workstation-baseline.mjs",
    "scripts/compose-smoke.mjs",
    "scripts/compose-smoke-diagnostics.mjs",
    "scripts/benchmark-collector.mjs",
    "scripts/benchmark-summary.mjs",
    "scripts/benchmark-telemetry.mjs",
  ];
  for (const path of bakedInputs) {
    assert.ok(workflow.includes(`      - "${path}"`), `missing workstation image build input: ${path}`);
  }
  assert.ok(!workflow.includes('      - "docs/**"'), "documentation must not trigger workstation image publication");
  assert.ok(!workflow.includes('      - ".github/workflows/**"'), "workflow-only changes must not publish a new image");
});

test("stages only the three release binaries and Dockerfile in a minimal local build context", () => {
  assert.deepEqual(collectorArtifactInstallCommands("/tmp/cargo-target", "/tmp/collector-context"), [
    ["stage collector runtime binary resilient-delivery-collector", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/resilient-delivery-collector", "/tmp/collector-context/resilient-delivery-collector"]],
    ["stage collector runtime binary compact", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/compact", "/tmp/collector-context/compact"]],
    ["stage collector runtime binary export_parquet", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/export_parquet", "/tmp/collector-context/export-parquet"]],
    ["stage prebuilt collector Dockerfile", "install", ["-D", "-m", "0644", "Dockerfile.collector-prebuilt", "/tmp/collector-context/Dockerfile"]],
  ]);
});

test("builds the workstation collector runtime from already validated release binaries", () => {
  assert.deepEqual(collectorImageBuildArgs("resilient-delivery-collector:local", "/tmp/collector-context"), [
    "build", "--tag", "resilient-delivery-collector:local", "/tmp/collector-context",
  ]);
});

test("prebuilt workstation runtime preserves the production collector image contract", async () => {
  const dockerfile = await readFile(new URL("../Dockerfile.collector-prebuilt", import.meta.url), "utf8");
  for (const fragment of [
    "FROM debian:trixie-slim",
    "COPY resilient-delivery-collector /usr/local/bin/collector",
    "COPY compact /usr/local/bin/compact",
    "COPY export-parquet /usr/local/bin/export-parquet",
    "USER 10001:10001",
    "VOLUME [\"/data\"]",
    "HEALTHCHECK",
    "ENTRYPOINT [\"/usr/local/bin/collector\"]",
  ]) assert.ok(dockerfile.includes(fragment), `missing runtime contract: ${fragment}`);
  assert.ok(!dockerfile.includes("cargo build"), "prebuilt runtime must not compile Rust a second time");
});

test("workstation image workflows rebuild when the prebuilt collector runtime recipe changes", async () => {
  const workflow = await readFile(new URL("../.github/workflows/workstation-runner-image.yml", import.meta.url), "utf8");
  const prWorkflow = await readFile(new URL("../.github/workflows/workstation-runner-image-pr.yml", import.meta.url), "utf8");
  assert.ok(workflow.includes('      - "Dockerfile.collector-prebuilt"'));
  assert.ok(prWorkflow.includes('      - "Dockerfile.collector-prebuilt"'));
});

test("CI and release workflows retain the established incremental Rust cache policy", async () => {
  const ci = await readFile(new URL("../.github/workflows/ci.yml", import.meta.url), "utf8");
  const release = await readFile(new URL("../.github/workflows/release.yml", import.meta.url), "utf8");
  for (const workflow of [ci, release]) {
    assert.ok(workflow.includes("shared-key: rust-collector"));
    assert.ok(!workflow.includes("rust-collector-no-incremental-v1"));
    assert.ok(!workflow.includes("CARGO_INCREMENTAL: 0"));
  }
});

test("workstation build-run metadata arguments do not invalidate expensive dependency layers", async () => {
  const dockerfile = await readFile(new URL("../Dockerfile.workstation", import.meta.url), "utf8");
  const dependencyLayers = dockerfile.indexOf("ENV CARGO_NET_OFFLINE=true");
  const buildMetadataArgs = dockerfile.indexOf("ARG BUILD_RUN_ID=");
  assert.ok(dependencyLayers >= 0, "offline Rust dependency layer must remain explicit");
  assert.ok(buildMetadataArgs > dependencyLayers, "run-specific build arguments must be declared after expensive toolchain and dependency layers");
});

test("both workstation image smoke paths skip repository-only workflow inspection", async () => {
  const workflow = await readFile(new URL("../.github/workflows/workstation-runner-image.yml", import.meta.url), "utf8");
  const prWorkflow = await readFile(new URL("../.github/workflows/workstation-runner-image-pr.yml", import.meta.url), "utf8");
  assert.ok(workflow.includes("--env WORKSTATION_IMAGE_SMOKE=1"), "final-image runtime must set stripped-image smoke mode");
  assert.ok(prWorkflow.includes("WORKSTATION_IMAGE_SMOKE=1"), "PR image build smoke must set stripped-image smoke mode");
});

test("PR image validation uses a separate BuildKit cache scope from the main multi-architecture build", async () => {
  const workflow = await readFile(new URL("../.github/workflows/workstation-runner-image.yml", import.meta.url), "utf8");
  const prWorkflow = await readFile(new URL("../.github/workflows/workstation-runner-image-pr.yml", import.meta.url), "utf8");
  assert.ok(workflow.includes("cache-from: type=gha,scope=workstation-runner"));
  assert.ok(prWorkflow.includes("cache-from: type=gha,scope=workstation-runner-pr"));
  assert.ok(prWorkflow.includes("cache-to: type=gha,mode=max,scope=workstation-runner-pr"));
});

test("dashboard build supplies a non-secret Compose interpolation token", () => {
  assert.deepEqual(collectorComposeBuildEnvironment(), {
    COLLECTOR_BEARER_TOKEN: "workstation-build-placeholder",
  });
});

test("only the dashboard Compose build receives the non-secret interpolation environment", () => {
  const commands = collectorBaselineCommands();
  const dashboardBuild = commands.find(([label]) => label === "docker compose build dashboard");
  assert.ok(dashboardBuild, "dashboard build command must remain in the full workstation baseline");
  assert.deepEqual(dashboardBuild[3], {
    COLLECTOR_BEARER_TOKEN: "workstation-build-placeholder",
  });
  for (const [label, , , env] of commands) {
    if (label !== "docker compose build dashboard") {
      assert.equal(env, undefined, `Compose placeholder must not be passed to ${label}`);
    }
  }
});


test("records Stage 1 completion only after the Compose smoke succeeds", async () => {
  const runner = await readFile(new URL("./workstation-readiness-runner.sh", import.meta.url), "utf8");
  const smoke = runner.indexOf('node scripts/compose-smoke.mjs > "$evidence_dir/workstation-compose-smoke.json"');
  const marker = runner.indexOf('touch "$evidence_dir/stage-1.completed"', smoke);
  const nextStage = runner.indexOf("# Stage 3:", smoke);
  assert.ok(smoke >= 0, "Stage 1 Compose smoke command must exist");
  assert.ok(marker > smoke, "Stage 1 receipt must be written after Compose smoke succeeds");
  assert.ok(nextStage > marker, "Stage 1 receipt must be written before Stage 3 begins");
  const stageStart = runner.indexOf('current_stage="stage-1"');
  const stageReset = runner.indexOf('current_stage=""', marker);
  assert.ok(stageStart >= 0 && stageStart < smoke, "Stage 1 failures must be attributed to Stage 1");
  assert.ok(stageReset > marker && stageReset < nextStage, "Stage 1 attribution must reset only after its receipt is written");
});
