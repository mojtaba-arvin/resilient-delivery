"use strict";

const ACTIVE_RUN_STATUSES = new Set(["queued", "in_progress", "waiting", "pending", "requested"]);

function selectObsoleteRuns({
  currentPullRequest,
  openPullRequests = [],
  runs = [],
  headRef,
  headSha,
  currentRunId,
}) {
  const skip = (reason) => ({ runs: [], reason });

  if (!headRef || !headSha) {
    return skip("The close event is missing its exact head ref or SHA.");
  }

  if (!currentPullRequest || currentPullRequest.state !== "closed") {
    return skip("The pull request is missing or has been reopened.");
  }

  if (
    currentPullRequest.head?.ref !== headRef ||
    currentPullRequest.head?.sha !== headSha
  ) {
    return skip("The pull request head changed after the close event.");
  }

  const sharedOpenHead = openPullRequests.find(
    (pull) =>
      pull.state === "open" &&
      pull.head?.ref === headRef &&
      pull.head?.sha === headSha,
  );
  if (sharedOpenHead) {
    return skip(`Open PR #${sharedOpenHead.number} still uses this branch and head.`);
  }

  const selected = runs.filter(
    (run) =>
      run.id !== currentRunId &&
      ACTIVE_RUN_STATUSES.has(run.status) &&
      run.event === "pull_request" &&
      run.head_branch === headRef &&
      run.head_sha === headSha,
  );

  return {
    runs: selected,
    reason: selected.length
      ? "Matched active runs for the exact closed PR head."
      : "No active runs match the exact closed PR head.",
  };
}

module.exports = { ACTIVE_RUN_STATUSES, selectObsoleteRuns };
