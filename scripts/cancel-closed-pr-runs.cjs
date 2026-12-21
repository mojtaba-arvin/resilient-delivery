const ACTIVE_WORKFLOW_STATUSES = new Set([
  "queued",
  "in_progress",
  "waiting",
  "pending",
  "requested",
]);

function selectRunsToCancel({
  closedPullRequest,
  currentPullRequest,
  openPullRequests = [],
  workflowRuns = [],
  currentRunId,
}) {
  const expectedNumber = closedPullRequest?.number;
  const expectedRef = closedPullRequest?.head?.ref;
  const expectedSha = closedPullRequest?.head?.sha;

  if (!expectedRef || !expectedSha || expectedNumber == null) {
    return { reason: "missing_closed_head", runs: [] };
  }

  if (!currentPullRequest || currentPullRequest.state !== "closed") {
    return { reason: "pr_reopened", runs: [] };
  }

  if (
    currentPullRequest.head?.ref !== expectedRef ||
    currentPullRequest.head?.sha !== expectedSha
  ) {
    return { reason: "head_changed", runs: [] };
  }

  const sameHeadOpenPr = openPullRequests.some((pull) =>
    pull.state === "open" &&
    pull.number !== expectedNumber &&
    pull.head?.ref === expectedRef &&
    pull.head?.sha === expectedSha
  );
  if (sameHeadOpenPr) {
    return { reason: "same_head_open_pr", runs: [] };
  }

  const runs = workflowRuns.filter((run) =>
    run.id !== currentRunId &&
    ACTIVE_WORKFLOW_STATUSES.has(run.status) &&
    run.event === "pull_request" &&
    run.head_branch === expectedRef &&
    run.head_sha === expectedSha
  );

  return {
    reason: runs.length > 0 ? "matching_runs" : "no_active_runs",
    runs,
  };
}

module.exports = {
  ACTIVE_WORKFLOW_STATUSES,
  selectRunsToCancel,
};
