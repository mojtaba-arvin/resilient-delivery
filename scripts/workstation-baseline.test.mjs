import test from "node:test";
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
  const summary = summarizeCommand("node --version", { code: 0, stdout: "v22.1.0\\n", duration_ms: 4 });
  assert.equal(summary.output, "v22.1.0");
});

test("marks a worktree clean only when git status succeeds and reports no changes", () => {
  assert.equal(isCleanWorktree({ code: 0, stdout: "" }), true);
  assert.equal(isCleanWorktree({ code: 0, stdout: "\\n" }), true);
  assert.equal(isCleanWorktree({ code: 0, stdout: " M README.md\\n" }), false);
  assert.equal(isCleanWorktree({ code: 128, stdout: "" }), false);
});
