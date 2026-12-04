export const ALLOWED_TYPES = new Set([
  "feat", "fix", "test", "docs", "refactor", "perf", "ci", "build",
  "chore", "revert", "security", "style", "spec", "merge",
]);

const HEADER = /^([a-z][a-z0-9-]*)(?:\(([a-z0-9]+(?:-[a-z0-9]+)*)\))?(!)?: (.+)$/;
const GENERATED_MERGE = /^(?:Merge pull request #[1-9][0-9]* from [A-Za-z0-9_.-]+\/[A-Za-z0-9_.\/-]+|Merge branch 'main' into (?:feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality)\/issue-[1-9][0-9]*-[a-z0-9]+(?:-[a-z0-9]+)*)$/;
const VAGUE = new Set(["updates", "work", "misc", "fix stuff", "wip"]);

export function validateCommitMessage(message) {
  const errors = [];
  if (typeof message !== "string" || message.trim().length === 0) {
    return ["commit message is empty"];
  }

  const subject = message.split(/\r?\n/, 1)[0];
  if (GENERATED_MERGE.test(subject)) return errors;
  if (subject !== subject.trim()) errors.push("subject must not have leading or trailing whitespace");
  if (subject.length > 100) errors.push(`subject is ${subject.length} characters; maximum is 100`);
  if (subject.endsWith(".")) errors.push("subject must not end with a period");

  const match = HEADER.exec(subject);
  if (!match) {
    errors.push("subject must match <type>(<optional-scope>)<optional-!>: <description>");
    return errors;
  }

  const [, type, , breaking, description] = match;
  if (!ALLOWED_TYPES.has(type)) errors.push(`type '${type}' is not allowed`);
  if (!description || description.trim().length === 0) errors.push("description must not be empty");
  if (description !== description.trim()) errors.push("description must not have leading or trailing whitespace");
  if (VAGUE.has(description.toLowerCase())) errors.push("description is too vague");
  if (breaking) {
    const footer = message.split(/\r?\n/).slice(1).find((line) => /^BREAKING CHANGE:\s*\S/.test(line));
    if (!footer) errors.push("a '!' breaking marker requires a non-empty BREAKING CHANGE: footer");
  }
  return errors;
}

export function validatePullRequest(title, commits, headRef = undefined) {
  const errors = [];
  const titleErrors = validateCommitMessage(title);
  for (const error of titleErrors) errors.push(`PR title: ${error}`);

  if (!Array.isArray(commits) || commits.length === 0) {
    errors.push("PR commit list is empty or malformed");
    return errors;
  }

  commits.forEach((item, index) => {
    const message = item?.commit?.message;
    const sha = typeof item?.sha === "string" ? item.sha.slice(0, 12) : `commit #${index + 1}`;
    if (typeof message !== "string") {
      errors.push(`${sha}: missing commit message`);
      return;
    }
    const parents = item?.parents;
    const parentShas = Array.isArray(parents)
      ? parents.map((parent) => parent?.sha)
      : [];
    const verifiedMainSync = (
      typeof headRef === "string"
      && message.split(/\r?\n/, 1)[0] === `Merge main into ${headRef}`
      && parentShas.length === 2
      && parentShas.every((parentSha) => (
        typeof parentSha === "string" && /^[0-9a-f]{40}$/.test(parentSha)
      ))
      && new Set(parentShas).size === 2
    );
    if (!verifiedMainSync) {
      for (const error of validateCommitMessage(message)) {
        errors.push(`${sha}: ${error}`);
      }
    }
  });
  return errors;
}

export async function fetchAllPullRequestCommits(apiUrl, repository, pullNumber, token, fetchImpl = fetch) {
  if (!apiUrl || !repository || !Number.isInteger(Number(pullNumber)) || Number(pullNumber) < 1 || !token) {
    throw new Error("GitHub API URL, repository, positive PR number, and token are required");
  }

  const root = apiUrl.replace(/\/$/, "");
  let next = `${root}/repos/${repository}/pulls/${pullNumber}/commits?per_page=100&page=1`;
  const visited = new Set();
  const commits = [];

  while (next) {
    if (visited.has(next)) throw new Error("GitHub API pagination repeated a URL; refusing incomplete validation");
    visited.add(next);
    const response = await fetchImpl(next, {
      headers: { Accept: "application/vnd.github+json", Authorization: `Bearer ${token}`, "X-GitHub-Api-Version": "2022-11-28" },
    });
    if (!response.ok) throw new Error(`GitHub API returned ${response.status} for PR commits`);
    const page = await response.json();
    if (!Array.isArray(page)) throw new Error("GitHub API returned a malformed PR commit page");
    commits.push(...page);
    const link = response.headers.get("link") || "";
    const match = link.match(/<([^>]+)>;\s*rel="?next"?/);
    next = match?.[1] || null;
  }

  if (commits.length === 0) throw new Error("GitHub API returned no PR commits; refusing to pass validation");
  return commits;
}
