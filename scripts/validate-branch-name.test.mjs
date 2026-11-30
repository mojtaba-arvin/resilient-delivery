import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import test from "node:test";

const script = fileURLToPath(new URL("./validate-branch-name.mjs", import.meta.url));

const allowedPrefixes = [
  "feat",
  "fix",
  "test",
  "docs",
  "refactor",
  "perf",
  "ci",
  "build",
  "chore",
  "audit",
  "quality",
];

test("accepts main as the only exception", () => {
  const output = execFileSync(process.execPath, [script, "main"], { encoding: "utf8" });
  assert.match(output, /PASS: main/);
});

for (const prefix of allowedPrefixes) {
  test(`accepts an Issue-linked branch with the ${prefix}/ prefix`, () => {
    const name = `${prefix}/issue-123-a-valid-task-slug`;
    const output = execFileSync(process.execPath, [script, name], { encoding: "utf8" });
    assert.match(output, new RegExp(`PASS: ${prefix}/issue-123-a-valid-task-slug`));
  });
}

const invalidNames = [
  "master",
  "develop",
  "agent/issue-1-do-work",
  "work/phase-1-foundation",
  "integration/complete",
  "release/issue-1-release",
  "hotfix/issue-1-fix",
  "dependabot/npm_and_yarn/pkg-1",
  "feat/add-feature",
  "feat/issue-add-feature",
  "feat/issue-1",
  "feat/issue-1-",
  "Feat/issue-1-bad-case",
  "feat/issue-1-Bad-Case",
  "feat/issue-1_bad_slug",
  "feat/issue-1--bad-slug",
  "feat/-issue-1-bad-slug",
  "feat/issue-1-bad-slug/",
  "feat/issue-1-bad-slug/extra",
  " feat/issue-1-bad-slug",
  "feat/issue-1-bad-slug ",
  "feat/issue-1-bad-slug\n",
];

for (const name of invalidNames) {
  test(`rejects invalid branch name ${JSON.stringify(name)}`, () => {
    const result = spawnSync(process.execPath, [script, name], { encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.match(result.stderr, /ERROR: invalid branch name/);
  });
}

test("CLI rejects a missing argument with usage and exit code 2", () => {
  const result = spawnSync(process.execPath, [script], { encoding: "utf8" });
  assert.equal(result.status, 2);
  assert.match(result.stderr, /Usage:/);
});

test("CLI accepts --help", () => {
  const result = spawnSync(process.execPath, [script, "--help"], { encoding: "utf8" });
  assert.equal(result.status, 0);
  assert.match(result.stderr, /Usage:/);
});
