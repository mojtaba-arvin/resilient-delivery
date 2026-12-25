import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";

const read = path => readFileSync(new URL(path, import.meta.url));
const json = path => JSON.parse(read(path).toString("utf8"));

test("engineering baseline files match the locked public Bootstrap source blobs", () => {
  const manifest = json("../bootstrap-manifest.json");
  assert.equal(
    manifest.desired_state.components["github-repository-bootstrap"].commit,
    "7d5c3fd57d4207b34ccaf002ae3140508101d24c",
  );
  const paths = [
    "../policies/engineering-baseline/v1/ISSUE-LIFECYCLE.md",
    "../policies/engineering-baseline/v1/README.md",
    "../policies/engineering-baseline/v1/STANDARD.md",
    "../policies/engineering-baseline/v1/engineering-policy.json",
    "../policies/engineering-baseline/v1/engineering-policy.schema.json",
  ];
  for (const relativePath of paths) {
    const repoPath = relativePath.slice(3);
    const lock = manifest.desired_state.managed_paths[repoPath];
    assert.equal(lock?.owner, "bootstrap-managed", `${repoPath} owner`);
    const digest = createHash("sha256").update(read(relativePath)).digest("hex");
    assert.equal(digest, lock.sha256, `${repoPath} source-blob SHA-256`);
  }
});

test("editable local engineering policy keeps dataset readiness out of merge gates", () => {
  const baseline = json("../policies/engineering-baseline/v1/engineering-policy.json");
  const local = json("../.github/engineering-policy.json");
  assert.equal(local.policy_id, baseline.policy_id);
  assert.equal(local.policy_version, baseline.policy_version);
  assert.equal(local.dataset_readiness.enabled, false);
  assert.equal(local.dataset_readiness.merge_gate, false);
  assert.equal(local.dataset_readiness.commercial_export_requires_explicit_authorization, true);
  assert.equal(
    json("../bootstrap-manifest.json").desired_state.managed_paths["../.github/engineering-policy.json"],
    undefined,
  );
  assert.equal(
    json("../bootstrap-manifest.json").desired_state.managed_paths[".github/engineering-policy.json"].owner,
    "repository-owned",
  );
});

test("repository-owned issue forms and PR template preserve telemetry and contribution guardrails", () => {
  const bug = read("../.github/ISSUE_TEMPLATE/bug_report.yml").toString("utf8");
  const feature = read("../.github/ISSUE_TEMPLATE/feature_request.yml").toString("utf8");
  const pr = read("../.github/PULL_REQUEST_TEMPLATE.md").toString("utf8");
  const agents = read("../AGENTS.md").toString("utf8");
  assert.match(bug, /Sanitized evidence/);
  assert.match(bug, /Never include secrets or customer data/);
  assert.match(feature, /Data, telemetry, and privacy considerations/);
  assert.match(feature, /Acceptance criteria/);
  assert.match(pr, /CI evidence matches this PR's exact head SHA/);
  assert.match(pr, /DCO sign-off/);
  assert.match(pr, /Maintainer-directed AI assistance/);
  assert.match(agents, /Repository-local controls remain authoritative/);
  assert.match(agents, /merge_gate: false/);
});

test("live-base commit identity validator self-tests and trusted workflow checkout boundaries", () => {
  execFileSync("python3", ["scripts/check_commit_identity.py", "--self-test"], {
    cwd: process.cwd(),
    stdio: "pipe",
  });

  const ci = read("../.github/workflows/ci.yml").toString("utf8");
  const workflowValidation = read("../.github/workflows/validate-workflows.yml").toString("utf8");
  const commitIdentity = read("../.github/workflows/commit-identity.yml").toString("utf8");
  const policyGates = read("../.github/workflows/trusted-policy-gates.yml").toString("utf8");

  assert.match(
    ci,
    /name: Check out trusted base-branch policy[\s\S]{0,500}ref: \$\{\{ github\.event\.pull_request\.base\.ref \}\}/,
  );
  // CI validates commit messages from the trusted base branch. Commit identity
  // is intentionally handled by the separate commit-identity workflow below.
  assert.match(
    workflowValidation,
    /name: Check out trusted base-branch identity validator[\s\S]{0,500}ref: \$\{\{ github\.event\.pull_request\.base\.ref \}\}/,
  );
  assert.match(
    commitIdentity,
    /name: Check out trusted base-branch validator[\s\S]{0,500}ref: \$\{\{ github\.event\.pull_request\.base\.ref \}\}/,
  );
  assert.match(
    policyGates,
    /name: Check out trusted base-branch policy only[\s\S]{0,500}ref: \$\{\{ github\.event\.pull_request\.base\.ref \}\}/,
  );
});


test("validator repair bootstrap is restricted to the exact maintainer-owned PR", () => {
  const workflowValidation = read("../.github/workflows/validate-workflows.yml").toString("utf8");
  const commitIdentity = read("../.github/workflows/commit-identity.yml").toString("utf8");
  const policyGates = read("../.github/workflows/trusted-policy-gates.yml").toString("utf8");
  for (const workflow of [workflowValidation, commitIdentity]) {
    assert.ok(workflow.includes("PR_AUTHOR: ${{ github.event.pull_request.user.login }}"));
    assert.ok(workflow.includes("PR_HEAD_REF: ${{ github.event.pull_request.head.ref }}"));
    assert.ok(workflow.includes("PR_HEAD_REPO: ${{ github.event.pull_request.head.repo.full_name }}"));
    assert.ok(workflow.includes("PR_BODY: ${{ github.event.pull_request.body }}"));
    assert.ok(workflow.includes('"$PR_AUTHOR" == "mojtaba-arvin"'));
    assert.ok(workflow.includes("fix/issue-358-identity-repair-issue-247-receipt-recovery-v1"));
    assert.ok(workflow.includes("maintainer-directed-ai-work"));
  }
  assert.ok(commitIdentity.includes("path=candidate/scripts/check_commit_identity.py"));
  assert.ok(workflowValidation.includes("validator=scripts/check_commit_identity.py"));
  assert.ok(policyGates.includes("working-directory: trusted"));
  assert.ok(!policyGates.includes("candidate/scripts/check_commit_identity.py"));
});


test("workstation image smoke excludes repository-only workflow inspection explicitly", () => {
  const workstationWorkflow = read("../.github/workflows/workstation-runner-image-pr.yml").toString("utf8");
  const cancellationTests = read("cancel-closed-pr-runs.test.mjs").toString("utf8");
  assert.ok(workstationWorkflow.includes("WORKSTATION_IMAGE_SMOKE=1 pnpm test"));
  assert.ok(cancellationTests.includes("skip: process.env.WORKSTATION_IMAGE_SMOKE === \"1\""));
  assert.ok(cancellationTests.includes("bootstrap-cancel-closed-pr-runs.yml"));
});
