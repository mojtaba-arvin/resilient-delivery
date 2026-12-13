import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const report = JSON.parse(readFileSync("artifacts/sdk-compatibility-report.json", "utf8"));
const spec = JSON.parse(readFileSync("spec/conformance/v1/cases.json", "utf8"));
const runtimes = ["web", "node", "python", "go"];

test("compatibility report is tied to the exact candidate and source blobs", () => {
  assert.equal(report.schemaVersion, 1);
  assert.equal(report.suiteVersion, spec.suiteVersion);
  assert.ok(report.candidateCommit);
  assert.ok(report.checkoutCommit);
  assert.match(report.conformanceSource.gitBlobSha, /^[0-9a-f]{40}$/);
  assert.match(report.telemetrySchemaSource.gitBlobSha, /^[0-9a-f]{40}$/);
  assert.ok(report.integrationSource.gitBlobSha);
  assert.match(report.workflowSource.gitBlobSha, /^[0-9a-f]{40}$/);
  for (const runtime of runtimes) {
    assert.ok(report.sdkSources[runtime], `missing source revision for ${runtime}`);
    assert.ok(report.sdkSources[runtime].files.length > 0);
    for (const file of report.sdkSources[runtime].files) {
      assert.ok(file.path);
      assert.match(file.gitBlobSha, /^[0-9a-f]{40}$/);
    }
    assert.equal(report.adapters[runtime], "passed");
    assert.ok(report.adapterSources[runtime].path);
    assert.match(report.adapterSources[runtime].gitBlobSha, /^[0-9a-f]{40}$/);
    assert.deepEqual(
      report.selectedCases[runtime],
      spec.cases.filter(testCase => testCase.appliesTo.includes(runtime)).map(testCase => testCase.id),
    );
    assert.deepEqual(report.skippedCases[runtime], spec.notApplicable?.[runtime] ?? {});
  }
  assert.ok(report.runtimes.web.testHostMatrix.length > 0);
  assert.ok(report.runtimes.web.reportRunner);
  assert.ok(report.runtimes.node.versions.length > 0);
  assert.ok(report.runtimes.node.reportRunner);
  assert.ok(report.runtimes.python.versions.length > 0);
  assert.ok(report.runtimes.python.reportRunner);
  assert.ok(report.runtimes.go.versions.length > 0);
  assert.ok(report.runtimes.go.reportRunner);
});

test("real-collector E2E cases are present and passed", () => {
  assert.deepEqual(
    report.realCollectorE2E,
    (spec.e2eCases ?? []).map(testCase => ({ id: testCase.id, runtime: testCase.runtime, status: "passed" })),
  );
});
