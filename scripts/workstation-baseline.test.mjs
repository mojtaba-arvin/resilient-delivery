import test from "node:test";
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { isCleanWorktree, parseArgs, summarizeCommand } from "./workstation-baseline.mjs";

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
