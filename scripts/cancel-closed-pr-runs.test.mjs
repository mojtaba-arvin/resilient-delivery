import assert from "node:assert/strict";
import { createRequire } from "node:module";
import test from "node:test";

const require = createRequire(import.meta.url);
const { selectRunsToCancel } = require("./cancel-closed-pr-runs.cjs");

const closedPullRequest = {
  number: 309,
  head: {
    ref: "test/issue-247-transport-retry-matrix",
    sha: "1bd25039277798a91bb90ad8279a770f358ff688",
  },
};

const currentClosedPullRequest = {
  number: 309,
  state: "closed",
  head: {
    ref: closedPullRequest.head.ref,
    sha: closedPullRequest.head.sha,
  },
};

function run(id, overrides = {}) {
  return {
    id,
    name: `validation-${id}`,
    status: "queued",
    event: "pull_request",
    head_branch: closedPullRequest.head.ref,
    head_sha: closedPullRequest.head.sha,
    ...overrides,
  };
}

test("selects only active runs matching exact head branch and SHA without PR associations", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: currentClosedPullRequest,
    currentRunId: 99,
    workflowRuns: [
      run(1),
      run(2, { status: "in_progress", pull_requests: [] }),
      run(7, { status: "requested" }),
      run(3, { head_branch: "unrelated/branch" }),
      run(4, { head_sha: "different-sha" }),
      run(5, { event: "push" }),
      run(6, { status: "completed" }),
      run(99),
    ],
  });

  assert.equal(result.reason, "matching_runs");
  assert.deepEqual(result.runs.map((item) => item.id), [1, 2, 7]);
});

test("does not cancel runs when the PR has been reopened", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: {
      ...currentClosedPullRequest,
      state: "open",
    },
    workflowRuns: [run(1)],
  });

  assert.equal(result.reason, "pr_reopened");
  assert.deepEqual(result.runs, []);
});

test("does not cancel runs when the PR head changed after the close event", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: {
      ...currentClosedPullRequest,
      head: {
        ...currentClosedPullRequest.head,
        sha: "newer-head-sha",
      },
    },
    workflowRuns: [run(1)],
  });

  assert.equal(result.reason, "head_changed");
  assert.deepEqual(result.runs, []);
});

test("does not cancel runs when another open PR uses the same exact head", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: currentClosedPullRequest,
    openPullRequests: [{
      number: 310,
      state: "open",
      head: {
        ref: closedPullRequest.head.ref,
        sha: closedPullRequest.head.sha,
      },
    }],
    workflowRuns: [run(1)],
  });

  assert.equal(result.reason, "same_head_open_pr");
  assert.deepEqual(result.runs, []);
});

test("returns a no-op for unrelated branches, SHAs, events, and completed runs", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: currentClosedPullRequest,
    workflowRuns: [
      run(1, { head_branch: "other/branch" }),
      run(2, { head_sha: "other-sha" }),
      run(3, { event: "push" }),
      run(4, { status: "completed" }),
    ],
  });

  assert.equal(result.reason, "no_active_runs");
  assert.deepEqual(result.runs, []);
});

test("rejects missing close-event head metadata", () => {
  const result = selectRunsToCancel({
    closedPullRequest: { number: 309, head: { ref: "test/branch" } },
    currentPullRequest: currentClosedPullRequest,
    workflowRuns: [run(1)],
  });

  assert.equal(result.reason, "missing_closed_head");
  assert.deepEqual(result.runs, []);
});

test("does not block cleanup for another open PR on the branch with a different SHA", () => {
  const result = selectRunsToCancel({
    closedPullRequest,
    currentPullRequest: currentClosedPullRequest,
    openPullRequests: [{
      number: 310,
      state: "open",
      head: {
        ref: closedPullRequest.head.ref,
        sha: "different-open-pr-sha",
      },
    }],
    workflowRuns: [run(1)],
  });

  assert.equal(result.reason, "matching_runs");
  assert.deepEqual(result.runs.map((item) => item.id), [1]);
});
