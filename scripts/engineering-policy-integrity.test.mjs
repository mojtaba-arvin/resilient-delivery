import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

const read = path => readFileSync(new URL(path, import.meta.url));
const json = path => JSON.parse(read(path).toString("utf8"));

test("engineering baseline files match the locked public Bootstrap source blobs", () => {
  const manifest = json("../bootstrap-manifest.json");
  assert.equal(
    manifest.desired_state.components["github-repository-bootstrap"].commit,
    "3294eca53f091268a8418afbb1574e97340fdfe0",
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
