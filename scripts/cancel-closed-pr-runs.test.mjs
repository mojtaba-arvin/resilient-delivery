import assert from "node:assert/strict";
import test from "node:test";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { selectObsoleteRuns } = require("./cancel-closed-pr-runs.cjs");

const pullNumber = 309;
const headRef = "test/issue-247-transport-retry-matrix";
const headSha = "1bd25039277798a91bb90ad8279a770f358ff688";

function closedPull(overrides = {}) {
  return {
    number: pullNumber,
    state: "closed",
    head: { ref: headRef, sha: headSha },
    ...overrides,
  };
}

function activeRun(overrides = {}) {
  return {
    id: 1001,
    name: "CI",
    event: "pull_request",
    status: "queued",
    head_branch: headRef,
    head_sha: headSha,
    pull_requests: [],
    ...overrides,
  };
}

test("selects exact-head PR runs when GitHub omits pull_requests associations", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.deepEqual(result.runs.map((run) => run.id), [1001, 1006]);
});

test("does not cancel runs after the PR has been reopened", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull({ state: "open" }),
    openPullRequests: [],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /reopened/);
});

test("does not cancel runs when the closed-event head is no longer current", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull({ head: { ref: headRef, sha: "newer-sha" } }),
    openPullRequests: [],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /head changed/);
});

test("does not cancel a branch still used by another open PR", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [
      { number: 310, state: "open", head: { ref: headRef, sha: headSha } },
    ],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /Open PR #310/);
});

test("selects only active pull_request runs for the exact branch and SHA", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [],
    runs: [
      activeRun(),
      activeRun({ id: 1006, status: "requested" }),
      activeRun({ id: 1002, head_sha: "different-sha" }),
      activeRun({ id: 1003, head_branch: "another-branch" }),
      activeRun({ id: 1004, event: "push" }),
      activeRun({ id: 1005, status: "completed" }),
      activeRun({ id: 9999 }),
    ],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.deepEqual(result.runs.map((run) => run.id), [1001]);
});

test("skips safely when the live PR cannot be read", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: null,
    openPullRequests: [],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.equal(result.runs.length, 0);
});

test("does not block cleanup for another open PR on the branch with a different SHA", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [
      { number: 310, state: "open", head: { ref: headRef, sha: "different-open-pr-sha" } },
    ],
    runs: [activeRun()],
    headRef,
    headSha,
    currentRunId: 9999,
  });

  assert.deepEqual(result.runs.map((run) => run.id), [1001]);
});

test("skips safely when the close event lacks exact head metadata", () => {
  const result = selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [],
    runs: [activeRun()],
    headRef: "",
    headSha: null,
    currentRunId: 9999,
  });

  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /missing its exact head ref or SHA/);
});

