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

test("every applicable shared case is registered by its SDK adapter", () => {
  const adapterPaths = {
    web: "sdk-web/test/conformance.test.ts",
    node: "sdk-node/conformance.test.mjs",
    python: "sdk-python/tests/test_conformance.py",
    go: "sdk-go/conformance_test.go",
  };
  const patterns = {
    web: /sharedCase\("([^"]+)"\)/g,
    node: /sharedCase\("([^"]+)"\)/g,
    python: /shared_case\("([^"]+)"\)/g,
    go: /sharedCase\(t,\s*"([^"]+)"\)/g,
  };

  assert.equal(new Set(spec.cases.map(testCase => testCase.id)).size, spec.cases.length, "case IDs must be unique");
  for (const runtime of runtimes) {
    const source = readFileSync(adapterPaths[runtime], "utf8");
    const referenced = [...new Set([...source.matchAll(patterns[runtime])].map(match => match[1]))].sort();
    const applicable = spec.cases
      .filter(testCase => testCase.appliesTo.includes(runtime))
      .map(testCase => testCase.id)
      .sort();
    assert.deepEqual(referenced, applicable, `adapter case coverage drift for ${runtime}`);

    const excluded = spec.cases
      .filter(testCase => !testCase.appliesTo.includes(runtime))
      .map(testCase => testCase.id)
      .sort();
    assert.deepEqual(Object.keys(spec.notApplicable?.[runtime] ?? {}).sort(), excluded,
      `every non-applicable case needs an explicit reason for ${runtime}`);
  }
});


test("transport compatibility report binds the shared v1.2 matrix and all four adapters", () => {
  const transportSpec = JSON.parse(readFileSync("spec/conformance/v1.2/transport.json", "utf8"));
  const expectedCases = [
    ...transportSpec.transport.retryableHttpStatuses.map(status => `transport.retryable-http.${status}`),
    ...transportSpec.transport.terminalHttpStatuses.map(status => `transport.terminal-http.${status}`),
    ...transportSpec.transport.retryableHttpStatuses.map(status => `transport.idempotent-post-replay.${status}`),
  ];
  assert.equal(report.transportSuite.path, "spec/conformance/v1.2/transport.json");
  assert.equal(report.transportSuite.suiteVersion, transportSpec.suiteVersion);
  assert.equal(report.transportSuite.extends, transportSpec.extends);
  assert.match(report.transportSuite.gitBlobSha, /^[0-9a-f]{40}$/);
  assert.deepEqual(report.transportSuite.transport, transportSpec.transport);
  const adapters = {
    web: { path: "sdk-web/test/client.test.ts", patterns: [
      /transportSuite\\.transport\\.retryableHttpStatuses/,
      /transportSuite\\.transport\\.terminalHttpStatuses/,
      /transportSuite\\.transport\\.idempotencyKey/,
    ] },
    node: { path: "sdk-node/index.test.mjs", patterns: [
      /transportSuite\\.transport\\.retryableHttpStatuses/,
      /transportSuite\\.transport\\.terminalHttpStatuses/,
      /transportSuite\\.transport\\.idempotencyKey/,
    ] },
    python: { path: "sdk-python/tests/test_client.py", patterns: [
      /TRANSPORT_SUITE\\["transport"\\]\\["retryableHttpStatuses"\\]/,
      /TRANSPORT_SUITE\\["transport"\\]\\["terminalHttpStatuses"\\]/,
      /TRANSPORT_SUITE\\["transport"\\]\\["idempotencyKey"\\]/,
    ] },
    go: { path: "sdk-go/client_test.go", patterns: [
      /suite\\.Transport\\.RetryableHTTPStatuses/,
      /suite\\.Transport\\.TerminalHTTPStatuses/,
      /suite\\.Transport\\.IdempotencyKey/,
    ] },
  };
  for (const runtime of runtimes) {
    const adapter = report.transportSuite.adapters[runtime];
    assert.equal(adapter.path, adapters[runtime].path);
    assert.match(adapter.gitBlobSha, /^[0-9a-f]{40}$/);
    assert.deepEqual(report.transportSuite.selectedCases[runtime], expectedCases);
    const source = readFileSync(adapter.path, "utf8");
    for (const pattern of adapters[runtime].patterns) {
      assert.match(source, pattern, `transport matrix assertion missing for ${runtime}: ${pattern}`);
    }
  }
});

test("compatibility report records declared minimum runtime versions without inventing a browser floor", () => {
  const webPackage = JSON.parse(readFileSync("sdk-web/package.json", "utf8"));
  const nodePackage = JSON.parse(readFileSync("sdk-node/package.json", "utf8"));
  const pythonProject = readFileSync("sdk-python/pyproject.toml", "utf8");
  const goModule = readFileSync("sdk-go/go.mod", "utf8");
  const pythonVersion = /^version\\s*=\\s*"([^"]+)"/m.exec(pythonProject)?.[1];
  const pythonMinimum = /^requires-python\\s*=\\s*"([^"]+)"/m.exec(pythonProject)?.[1];
  const goMinimum = /^go\\s+([0-9.]+)/m.exec(goModule)?.[1];
  assert.equal(report.minimumVersions.web.sdkVersion, webPackage.version);
  assert.equal(report.minimumVersions.web.runtime.name, "browser");
  assert.equal(report.minimumVersions.web.runtime.minimumVersion, null);
  assert.equal(report.minimumVersions.web.runtime.status, "NOT_DECLARED");
  assert.ok(report.minimumVersions.web.runtime.requiredApis.includes("Fetch"));
  assert.equal(report.minimumVersions.node.sdkVersion, nodePackage.version);
  assert.equal(report.minimumVersions.node.runtime.minimumVersion, nodePackage.engines.node);
  assert.equal(report.minimumVersions.python.sdkVersion, pythonVersion);
  assert.equal(report.minimumVersions.python.runtime.minimumVersion, pythonMinimum);
  assert.equal(report.minimumVersions.go.runtime.minimumVersion, goMinimum);
  assert.equal(report.minimumVersions.go.publication, "unpublished");
});

test("receipt compatibility report binds the additive v1.2 suite and all four adapters", () => {
  const receiptSpec = JSON.parse(readFileSync("spec/conformance/v1.2/receipt.json", "utf8"));
  assert.equal(report.receiptSuite.suiteVersion, receiptSpec.suiteVersion);
  assert.equal(report.receiptSuite.contract, receiptSpec.contract);
  assert.equal(report.receiptSuite.path, "spec/conformance/v1.2/receipt.json");
  assert.match(report.receiptSuite.gitBlobSha, /^[0-9a-f]{40}$/);
  assert.equal(report.receiptSuite.contractImplementation.path, "scripts/delivery-receipt-contract.mjs");
  assert.match(report.receiptSuite.contractImplementation.gitBlobSha, /^[0-9a-f]{40}$/);
  assert.equal(report.receiptSuite.schema.path, "spec/delivery-receipt-v1.schema.json");
  assert.match(report.receiptSuite.schema.gitBlobSha, /^[0-9a-f]{40}$/);
  const receiptConsumptionPatterns = {
    web: /suite\.cases/,
    node: /suite\.cases/,
    python: /SUITE\["cases"\]/,
    go: /suite\.Cases/,
  };

  const receiptValidationPatterns = {
    web: /suite\.validationCases[\s\S]*suite\.compatibilityCases/,
    node: /suite\.validationCases[\s\S]*suite\.compatibilityCases/,
    python: /SUITE\["validationCases"\][\s\S]*SUITE\["compatibilityCases"\]/,
    go: /suite\.ValidationCases[\s\S]*suite\.CompatibilityCases/,
  };
  for (const runtime of runtimes) {
    const adapter = report.receiptSuite.adapters[runtime];
    assert.ok(adapter.path);
    assert.match(adapter.gitBlobSha, /^[0-9a-f]{40}$/);
    assert.deepEqual(report.receiptSuite.selectedCases[runtime], [...receiptSpec.cases, ...receiptSpec.validationCases, ...receiptSpec.compatibilityCases].map(testCase => testCase.id));
    const source = readFileSync(adapter.path, "utf8");
    assert.match(source, receiptConsumptionPatterns[runtime], `receipt transition vectors are not consumed by ${runtime}`);
    assert.match(source, receiptValidationPatterns[runtime], `receipt validation/compatibility vectors are not consumed by ${runtime}`);
  }
});
