import test from "node:test";
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { collectorArtifactInstallCommands, collectorImageBuildArgs, isCleanWorktree, parseArgs, summarizeCommand } from "./workstation-baseline.mjs";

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

test("stages only the three release binaries as a minimal named build context", () => {
  assert.deepEqual(collectorArtifactInstallCommands("/tmp/cargo-target", "/tmp/collector-artifacts"), [
    ["stage collector runtime binary resilient-delivery-collector", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/resilient-delivery-collector", "/tmp/collector-artifacts/resilient-delivery-collector"]],
    ["stage collector runtime binary compact", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/compact", "/tmp/collector-artifacts/compact"]],
    ["stage collector runtime binary export_parquet", "install", ["-D", "-m", "0755", "/tmp/cargo-target/release/export_parquet", "/tmp/collector-artifacts/export-parquet"]],
  ]);
});

test("builds the workstation collector runtime from already validated release binaries", () => {
  assert.deepEqual(collectorImageBuildArgs("resilient-delivery-collector:local", "/tmp/collector-artifacts"), [
    "buildx", "build", "--load", "--build-context", "collector-binaries=/tmp/collector-artifacts",
    "--file", "Dockerfile.collector-prebuilt", "--tag", "resilient-delivery-collector:local", ".",
  ]);
});

test("prebuilt workstation runtime preserves the production collector image contract", async () => {
  const dockerfile = await readFile(new URL("../Dockerfile.collector-prebuilt", import.meta.url), "utf8");
  for (const fragment of [
    "FROM debian:bookworm-slim",
    "COPY --from=collector-binaries /resilient-delivery-collector /usr/local/bin/collector",
    "COPY --from=collector-binaries /compact /usr/local/bin/compact",
    "COPY --from=collector-binaries /export-parquet /usr/local/bin/export-parquet",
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
