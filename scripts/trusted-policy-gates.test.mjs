import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const workflow = readFileSync(new URL("../.github/workflows/trusted-policy-gates.yml", import.meta.url), "utf8");

test("trusted policy gate is driven by pull_request_target and revalidates every required event", () => {
  assert.match(workflow, /^  pull_request_target:\n/m);
  for (const event of ["opened", "synchronize", "reopened", "edited", "labeled", "unlabeled", "ready_for_review"]) {
    assert.match(workflow, new RegExp(`^      - ${event.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*$`, "m"));
  }
});

test("trusted gate has read-only permissions and a stable check name", () => {
  assert.match(workflow, /^permissions:\n  contents: read\n  pull-requests: read\s*$/m);
  assert.match(workflow, /^  policy-gates:\s*$/m);
  assert.doesNotMatch(workflow, /^\s+(?:contents|pull-requests): write\s*$/m);
  assert.doesNotMatch(workflow, /secrets\./);
});

test("only the base commit is checked out, with credentials persistence disabled", () => {
  assert.match(workflow, /uses: actions\/checkout@11bd71901bbe5b1630ceea73d27597364c9af683/);
  assert.match(workflow, /ref: \$\{\{ github\.sha \}\}/);
  assert.match(workflow, /path: trusted/);
  assert.match(workflow, /persist-credentials: false/);
  assert.doesNotMatch(workflow, /pull_request\.head\.sha/);
  assert.doesNotMatch(workflow, /ref:.*pull_request\.head/);
});

test("all branch, title/commit, and identity validators execute from trusted checkout", () => {
  assert.match(workflow, /working-directory: trusted[\s\S]*?node scripts\/validate-branch-name\.mjs/);
  assert.match(workflow, /working-directory: trusted[\s\S]*?node scripts\/check_pull_request_commit_messages\.mjs/);
  assert.match(workflow, /working-directory: trusted[\s\S]*?python3 scripts\/check_commit_identity\.py/);
});
