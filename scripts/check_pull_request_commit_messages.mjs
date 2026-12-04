import {
  fetchAllPullRequestCommits,
  validatePullRequest,
} from "./commit-message-policy.mjs";

const apiUrl = process.env.GITHUB_API_URL || "https://api.github.com";
const repository = process.env.GITHUB_REPOSITORY;
const pullNumber = Number(process.env.PR_NUMBER);
const token = process.env.GITHUB_TOKEN;

if (!repository || !Number.isInteger(pullNumber) || pullNumber < 1 || !token) {
  throw new Error("GITHUB_REPOSITORY, positive PR_NUMBER, and GITHUB_TOKEN are required");
}

const root = apiUrl.replace(/\/$/, "");
const response = await fetch(`${root}/repos/${repository}/pulls/${pullNumber}`, {
  headers: {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${token}`,
    "X-GitHub-Api-Version": "2022-11-28",
  },
});

if (!response.ok) {
  throw new Error(`GitHub API returned ${response.status} while reading PR #${pullNumber}`);
}

const pullRequest = await response.json();
const commits = await fetchAllPullRequestCommits(apiUrl, repository, pullNumber, token);
const errors = validatePullRequest(pullRequest.title, commits, pullRequest.head?.ref);

if (errors.length > 0) {
  for (const error of errors) console.error(error);
  process.exitCode = 1;
} else {
  console.log(`Validated PR #${pullNumber} title and ${commits.length} commit messages using trusted base-branch policy.`);
}
