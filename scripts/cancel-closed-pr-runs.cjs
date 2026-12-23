"use strict";

const ACTIVE_RUN_STATUSES = new Set([
  "queued",
  "in_progress",
  "waiting",
  "pending",
  "requested",
]);

function selectObsoleteRuns({
  currentPullRequest,
  openPullRequests = [],
  runs = [],
  headRepository,
  headRef,
  headSha,
  currentRunId,
}) {
  const skip = (reason) => ({ runs: [], reason });

  if (!headRepository || !headRef || !headSha) {
    return skip("The close event is missing its exact head repository, ref, or SHA.");
  }

  if (!currentPullRequest || currentPullRequest.state !== "closed") {
    return skip("The pull request is missing or has been reopened.");
  }

  if (
    currentPullRequest.head?.repo?.full_name !== headRepository ||
    currentPullRequest.head?.ref !== headRef ||
    currentPullRequest.head?.sha !== headSha
  ) {
    return skip("The pull request head repository, ref, or SHA changed after the close event.");
  }

  const sharedOpenHead = openPullRequests.find(
    (pull) =>
      pull.state === "open" &&
      pull.head?.repo?.full_name === headRepository &&
      pull.head?.ref === headRef &&
      pull.head?.sha === headSha,
  );
  if (sharedOpenHead) {
    return skip(`Open PR #${sharedOpenHead.number} still uses this exact head repository and commit.`);
  }

  const selected = runs.filter(
    (run) =>
      run.id !== currentRunId &&
      ACTIVE_RUN_STATUSES.has(run.status) &&
      run.event === "pull_request" &&
      run.head_repository?.full_name === headRepository &&
      run.head_branch === headRef &&
      run.head_sha === headSha,
  );

  return {
    runs: selected,
    reason: selected.length
      ? "Matched active runs for the exact closed PR head repository, branch, and SHA."
      : "No active runs match the exact closed PR head repository, branch, and SHA.",
  };
}

async function cancelRunSafely({ runId, cancelWorkflowRun }) {
  try {
    await cancelWorkflowRun(runId);
    return { cancelled: true };
  } catch (error) {
    if (error?.status === 409) {
      return {
        cancelled: false,
        reason: "Cancellation conflicted (HTTP 409); the run may have transitioned before cancellation.",
      };
    }
    throw error;
  }
}

module.exports = { ACTIVE_RUN_STATUSES, selectObsoleteRuns, cancelRunSafely };
