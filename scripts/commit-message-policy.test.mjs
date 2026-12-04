import test from "node:test";
import assert from "node:assert/strict";
import {
  fetchAllPullRequestCommits,
  validateCommitMessage,
  validatePullRequest,
} from "./commit-message-policy.mjs";

test("accepts established types, optional scopes, and unscoped subjects", () => {
  for (const subject of [
    "feat(sdk): add adaptive route selection",
    "fix: handle timeout",
    "security(auth): reject unsigned policies",
    "style(sdk): normalize option names",
    "spec(telemetry): define retry metadata",
    "merge(workflows): preserve generated merge metadata",
  ]) assert.deepEqual(validateCommitMessage(subject), [], subject);
});

test("rejects malformed headers, unknown or uppercase types, and uppercase scopes", () => {
  for (const subject of [
    "Feat(sdk): add route selection",
    "unknown(sdk): add route selection",
    "feat(SDK): add route selection",
    "feat sdk: add route selection",
    "feat(sdk):",
  ]) assert.notDeepEqual(validateCommitMessage(subject), [], subject);
});

test("rejects empty, vague, whitespace-padded, overlong, and punctuated subjects", () => {
  assert.ok(validateCommitMessage("").length);
  assert.ok(validateCommitMessage("   ").length);
  assert.ok(validateCommitMessage("chore(git): updates").length);
  assert.ok(validateCommitMessage("fix: fix stuff").length);
  assert.ok(validateCommitMessage("fix:  handle timeout").length);
  assert.ok(validateCommitMessage("fix: handle timeout.").length);
  assert.ok(validateCommitMessage(`docs: ${"a".repeat(95)}`).length);
});

test("requires a non-empty BREAKING CHANGE footer when ! is present", () => {
  assert.ok(validateCommitMessage("feat(api)!: remove legacy field").some((x) => x.includes("BREAKING CHANGE")));
  assert.ok(validateCommitMessage("feat(api)!: remove legacy field\n\nBREAKING CHANGE:   ").length);
  assert.deepEqual(
    validateCommitMessage("feat(api)!: remove legacy field\n\nBREAKING CHANGE: clients must use the replacement"),
    [],
  );
});

test("allows only exact GitHub-generated merge subjects for PR merges and main-branch syncs", () => {
  assert.deepEqual(validateCommitMessage("Merge pull request #123 from owner/topic"), []);
  assert.deepEqual(
    validateCommitMessage("Merge branch 'main' into docs/issue-24-evidence-package-refresh"),
    [],
  );
  assert.deepEqual(
    validateCommitMessage("Merge branch 'main' into chore/issue-41-enforce-branch-naming-rollout"),
    [],
  );
  for (const subject of [
    "Merge branch 'release' into docs/issue-24-evidence-package-refresh",
    "Merge branch 'main' into agent/issue-24-evidence-package-refresh",
    "Merge branch 'main' into docs/issue-24",
    "Merge branch 'main'",
  ]) assert.ok(validateCommitMessage(subject).length, subject);
});

test("rejects invalid PR title and invalid non-head commit", () => {
  const commits = [
    { sha: "a".repeat(40), commit: { message: "feat(sdk): add route selection" } },
    { sha: "b".repeat(40), commit: { message: "updates" } },
  ];
  const errors = validatePullRequest("WIP", commits);
  assert.ok(errors.some((x) => x.startsWith("PR title:")));
  assert.ok(errors.some((x) => x.startsWith("bbbbbbbbbbbb")));
});

test("fails closed for missing or malformed commit lists", () => {
  assert.ok(validatePullRequest("feat(sdk): add route selection", []).length);
  assert.ok(validatePullRequest("feat(sdk): add route selection", [{ sha: "abc" }]).length);
});

test("fetches every PR commit page until the API has no next link", async () => {
  const calls = [];
  const fetchImpl = async (url) => {
    calls.push(url);
    if (calls.length === 1) {
      return new Response(JSON.stringify([{ sha: "first", commit: { message: "feat: add first" } }]), {
        status: 200,
        headers: { link: '<https://api.github.test/repos/o/r/pulls/7/commits?per_page=100&page=2>; rel="next"' },
      });
    }
    return new Response(JSON.stringify([{ sha: "second", commit: { message: "fix: handle second" } }]), { status: 200 });
  };
  const commits = await fetchAllPullRequestCommits("https://api.github.test", "o/r", 7, "token", fetchImpl);
  assert.equal(commits.length, 2);
  assert.equal(calls.length, 2);
});

test("fails closed when the API fails or returns malformed pagination data", async () => {
  await assert.rejects(
    fetchAllPullRequestCommits("https://api.github.test", "o/r", 7, "token", async () => new Response("denied", { status: 403 })),
    /403/,
  );
  await assert.rejects(
    fetchAllPullRequestCommits("https://api.github.test", "o/r", 7, "token", async () => new Response("{}", { status: 200 })),
    /malformed/,
  );
});

test("fails closed when the API repeats a pagination URL", async () => {
  const fetchImpl = async () => new Response("[]", {
    status: 200,
    headers: { link: '<https://api.github.test/repos/o/r/pulls/7/commits?per_page=100&page=1>; rel="next"' },
  });
  await assert.rejects(
    fetchAllPullRequestCommits("https://api.github.test", "o/r", 7, "token", fetchImpl),
    /repeated a URL/,
  );
});

test("accepts main-sync merge commits only for the exact PR head and two valid parents", () => {
  const branch = "feat/issue-100-immutable-candidate-digests";
  const title = "ci(policy): verify main-sync merge commit identity";
  const commit = {
    sha: "a".repeat(40),
    commit: { message: `Merge main into ${branch}` },
    parents: [
      { sha: "b".repeat(40) },
      { sha: "c".repeat(40) },
    ],
  };

  assert.deepEqual(validatePullRequest(title, [commit], branch), []);
  assert.ok(validatePullRequest(title, [commit], `${branch}-other`).length);
  assert.ok(
    validatePullRequest(title, [{
      ...commit,
      parents: [{ sha: "b".repeat(40) }],
    }], branch).length,
  );
  assert.ok(
    validatePullRequest(title, [{
      ...commit,
      parents: [
        { sha: "b".repeat(40) },
        { sha: "c".repeat(40) },
        { sha: "d".repeat(40) },
      ],
    }], branch).length,
  );
  assert.ok(
    validatePullRequest(title, [{
      ...commit,
      parents: [{ sha: "not-a-commit" }, { sha: "c".repeat(40) }],
    }], branch).length,
  );
});

test("does not allow a main-sync merge subject without verified PR head context", () => {
  const branch = "feat/issue-100-immutable-candidate-digests";
  const commit = {
    sha: "a".repeat(40),
    commit: { message: `Merge main into ${branch}` },
    parents: [{ sha: "b".repeat(40) }, { sha: "c".repeat(40) }],
  };
  assert.ok(validatePullRequest(
    "ci(policy): verify main-sync merge commit identity",
    [commit],
  ).length);
});
