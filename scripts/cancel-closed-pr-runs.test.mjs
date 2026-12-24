import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { selectObsoleteRuns, cancelRunSafely } = require("./cancel-closed-pr-runs.cjs");

const pullNumber = 309;
const headRepository = "mojtaba-arvin/resilient-delivery";
const headRef = "test/issue-247-transport-retry-matrix";
const headSha = "1bd25039277798a91bb90ad8279a770f358ff688";

function closedPull(overrides = {}) {
  return {
    number: pullNumber,
    state: "closed",
    head: {
      ref: headRef,
      sha: headSha,
      repo: { full_name: headRepository, owner: { login: "mojtaba-arvin" } },
    },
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
    head_repository: { full_name: headRepository },
    pull_requests: [],
    ...overrides,
  };
}

function select(runs, overrides = {}) {
  return selectObsoleteRuns({
    currentPullRequest: closedPull(),
    openPullRequests: [],
    runs,
    headRepository,
    headRef,
    headSha,
    currentRunId: 9999,
    ...overrides,
  });
}

test("selects exact-head PR runs when GitHub omits pull_requests associations", () => {
  const result = select([activeRun()]);
  assert.deepEqual(result.runs.map((run) => run.id), [1001]);
});

test("does not cancel runs after the PR has been reopened", () => {
  const result = select([activeRun()], {
    currentPullRequest: closedPull({ state: "open" }),
  });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /reopened/);
});

test("does not cancel runs when the closed-event head is no longer current", () => {
  const result = select([activeRun()], {
    currentPullRequest: closedPull({
      head: {
        ref: headRef,
        sha: "newer-sha",
        repo: { full_name: headRepository, owner: { login: "mojtaba-arvin" } },
      },
    }),
  });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /head repository, ref, or SHA changed/);
});

test("does not cancel a branch still used by another open PR on the exact head", () => {
  const result = select([activeRun()], {
    openPullRequests: [
      {
        number: 310,
        state: "open",
        head: {
          ref: headRef,
          sha: headSha,
          repo: { full_name: headRepository },
        },
      },
    ],
  });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /Open PR #310/);
});

test("selects requested runs and excludes unrelated, completed, and current runs", () => {
  const result = select([
    activeRun(),
    activeRun({ id: 1006, status: "requested" }),
    activeRun({
      id: 1010,
      head_repository: { full_name: "contributor/resilient-delivery" },
    }),
    activeRun({ id: 1002, head_sha: "different-sha" }),
    activeRun({ id: 1003, head_branch: "another-branch" }),
    activeRun({ id: 1004, event: "push" }),
    activeRun({ id: 1005, status: "completed" }),
    activeRun({ id: 9999 }),
  ]);
  assert.deepEqual(result.runs.map((run) => run.id), [1001, 1006]);
});

test("does not block cleanup for another open PR on the same branch with a different SHA", () => {
  const result = select([activeRun()], {
    openPullRequests: [
      {
        number: 310,
        state: "open",
        head: {
          ref: headRef,
          sha: "different-open-pr-sha",
          repo: { full_name: headRepository },
        },
      },
    ],
  });
  assert.deepEqual(result.runs.map((run) => run.id), [1001]);
});

test("does not block cleanup for an open PR from another fork with the same branch and SHA", () => {
  const result = select([activeRun()], {
    openPullRequests: [
      {
        number: 311,
        state: "open",
        head: {
          ref: headRef,
          sha: headSha,
          repo: { full_name: "contributor/resilient-delivery" },
        },
      },
    ],
  });
  assert.deepEqual(result.runs.map((run) => run.id), [1001]);
});

test("skips safely when exact head repository metadata is missing", () => {
  const result = select([activeRun()], { headRepository: null });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /missing its exact head repository/);
});

test("skips safely when the live PR head repository differs from the close event", () => {
  const result = select([activeRun()], {
    currentPullRequest: closedPull({
      head: {
        ref: headRef,
        sha: headSha,
        repo: { full_name: "contributor/resilient-delivery" },
      },
    }),
  });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /head repository, ref, or SHA changed/);
});

test("skips safely when the close event lacks exact head metadata", () => {
  const result = select([activeRun()], {
    headRepository: "",
    headRef: "",
    headSha: null,
  });
  assert.equal(result.runs.length, 0);
  assert.match(result.reason, /missing its exact head repository, ref, or SHA/);
});

test("treats a cancellation 409 as a safe race and continues", async () => {
  const result = await cancelRunSafely({
    runId: 1006,
    cancelWorkflowRun: async () => {
      const error = new Error("conflict");
      error.status = 409;
      throw error;
    },
  });
  assert.deepEqual(result, {
    cancelled: false,
    reason: "Cancellation conflicted (HTTP 409); the run may have transitioned before cancellation.",
  });
});

test("propagates non-conflict cancellation errors", async () => {
  const failure = new Error("forbidden");
  failure.status = 403;
  await assert.rejects(
    cancelRunSafely({
      runId: 1006,
      cancelWorkflowRun: async () => {
        throw failure;
      },
    }),
    failure,
  );
});

test("reports accepted cancellation", async () => {
  const result = await cancelRunSafely({
    runId: 1006,
    cancelWorkflowRun: async () => ({ status: 202 }),
  });
  assert.deepEqual(result, { cancelled: true });
});

test(
  "loads trusted cancellation policy from the live base-branch ref",
  { skip: process.env.WORKSTATION_IMAGE_SMOKE === "1" },
  () => {
    const workflow = readFileSync(
      new URL("../.github/workflows/bootstrap-cancel-closed-pr-runs.yml", import.meta.url),
      "utf8",
    );
    assert.match(
      workflow,
      /name: Check out trusted base-branch cancellation policy[\s\S]{0,500}ref: \$\{\{ github\.event\.pull_request\.base\.ref \}\}/,
    );
  },
);
