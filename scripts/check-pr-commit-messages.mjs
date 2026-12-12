#!/usr/bin/env node
import { fetchAllPullRequestCommits, validatePullRequest } from "./commit-message-policy.mjs";

async function main() {
  const { GITHUB_API_URL, GITHUB_REPOSITORY, PR_NUMBER, PR_TITLE, PR_HEAD_REF, GITHUB_TOKEN } = process.env;
  if (!PR_TITLE) throw new Error("PR_TITLE is required");
  if (!PR_HEAD_REF) throw new Error("PR_HEAD_REF is required");
  const commits = await fetchAllPullRequestCommits(
    GITHUB_API_URL || "https://api.github.com",
    GITHUB_REPOSITORY,
    PR_NUMBER,
    GITHUB_TOKEN,
  );
  const errors = validatePullRequest(PR_TITLE, commits, PR_HEAD_REF);
  if (errors.length) {
    console.error("Commit-message policy validation failed:");
    for (const error of errors) console.error(`- ${error}`);
    process.exitCode = 1;
    return;
  }
  console.log(`Commit-message policy passed for PR #${PR_NUMBER}: title and ${commits.length} commit(s) validated.`);
}

main().catch((error) => {
  console.error(`Commit-message policy validation could not complete: ${error.message}`);
  process.exitCode = 1;
});
