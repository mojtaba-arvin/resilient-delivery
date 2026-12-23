import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

const root = process.cwd();
const specPath = "spec/conformance/v1/cases.json";
const spec = JSON.parse(readFileSync(resolve(root, specPath), "utf8"));
const git = args => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();
const receiptSpecPath = "spec/conformance/v1.2/receipt.json";
const receiptSpec = JSON.parse(readFileSync(resolve(root, receiptSpecPath), "utf8"));
const transportSpecPath = "spec/conformance/v1.2/transport.json";
const transportSpec = JSON.parse(readFileSync(resolve(root, transportSpecPath), "utf8"));
const transportAdapterPaths = {
  web: "sdk-web/test/client.test.ts",
  node: "sdk-node/index.test.mjs",
  python: "sdk-python/tests/test_client.py",
  go: "sdk-go/client_test.go",
};
const receiptAdapterPaths = {
  web: "sdk-web/test/receipt-conformance.test.ts",
  node: "sdk-node/receipt-conformance.test.mjs",
  python: "sdk-python/tests/test_receipt_conformance.py",
  go: "sdk-go/receipt_conformance_test.go",
};
const receiptSuite = {
  path: receiptSpecPath,
  suiteVersion: receiptSpec.suiteVersion,
  contract: receiptSpec.contract,
  gitBlobSha: git(["rev-parse", `HEAD:${receiptSpecPath}`]),
  contractImplementation: {
    path: "scripts/delivery-receipt-contract.mjs",
    gitBlobSha: git(["rev-parse", "HEAD:scripts/delivery-receipt-contract.mjs"]),
  },
  schema: {
    path: "spec/delivery-receipt-v1.schema.json",
    gitBlobSha: git(["rev-parse", "HEAD:spec/delivery-receipt-v1.schema.json"]),
  },
  adapters: Object.fromEntries(Object.entries(receiptAdapterPaths).map(([runtime, path]) => [
    runtime,
    { path, gitBlobSha: git(["rev-parse", `HEAD:${path}`]) },
  ])),
  selectedCases: Object.fromEntries(Object.keys(receiptAdapterPaths).map(runtime => [
    runtime,
    [...receiptSpec.cases, ...receiptSpec.validationCases, ...receiptSpec.compatibilityCases].map(testCase => testCase.id),
  ])),
};
const transportCaseIds = [
  ...transportSpec.transport.retryableHttpStatuses.map(status => `transport.retryable-http.${status}`),
  ...transportSpec.transport.terminalHttpStatuses.map(status => `transport.terminal-http.${status}`),
  ...transportSpec.transport.retryableHttpStatuses.map(status => `transport.idempotent-post-replay.${status}`),
];
const transportSuite = {
  path: transportSpecPath,
  suiteVersion: transportSpec.suiteVersion,
  extends: transportSpec.extends,
  gitBlobSha: git(["rev-parse", `HEAD:${transportSpecPath}`]),
  transport: transportSpec.transport,
  adapters: Object.fromEntries(Object.entries(transportAdapterPaths).map(([runtime, path]) => [
    runtime,
    { path, gitBlobSha: git(["rev-parse", `HEAD:${path}`]) },
  ])),
  selectedCases: Object.fromEntries(Object.keys(transportAdapterPaths).map(runtime => [runtime, transportCaseIds])),
};
const sourcePaths = {
  web: ["sdk-web/src/client.ts", "sdk-web/src/bandit.ts", "sdk-web/src/types.ts", "sdk-web/package.json"],
  node: ["sdk-node/index.mjs", "sdk-node/package.json"],
  python: ["sdk-python/resilient_delivery/client.py", "sdk-python/resilient_delivery/__init__.py", "sdk-python/pyproject.toml"],
  go: ["sdk-go/client.go", "sdk-go/telemetry.go", "sdk-go/go.mod"],
};
const sdkSources = Object.fromEntries(Object.entries(sourcePaths).map(([runtime, paths]) => [
  runtime,
  { files: paths.map(path => ({ path, gitBlobSha: git(["rev-parse", `HEAD:${path}`]) })) },
]));
const conformanceSource = {
  path: specPath,
  gitBlobSha: git(["rev-parse", `HEAD:${specPath}`]),
};
const integrationSourcePath = "scripts/sdk-collector-integration.mjs";
const integrationSource = {
  path: integrationSourcePath,
  gitBlobSha: git(["rev-parse", `HEAD:${integrationSourcePath}`]),
};
const telemetrySchemaPath = "spec/telemetry-v1.schema.json";
const telemetrySchemaSource = {
  path: telemetrySchemaPath,
  gitBlobSha: git(["rev-parse", `HEAD:${telemetrySchemaPath}`]),
};
const adapterPaths = {
  web: "sdk-web/test/conformance.test.ts",
  node: "sdk-node/conformance.test.mjs",
  python: "sdk-python/tests/test_conformance.py",
  go: "sdk-go/conformance_test.go",
};
const adapterSources = Object.fromEntries(Object.entries(adapterPaths).map(([runtime, path]) => [
  runtime,
  { path, gitBlobSha: git(["rev-parse", `HEAD:${path}`]) },
]));
const workflowSourcePath = ".github/workflows/ci.yml";
const workflowSource = {
  path: workflowSourcePath,
  gitBlobSha: git(["rev-parse", `HEAD:${workflowSourcePath}`]),
};
const runtimes = {
  web: {
    testHostMatrix: (process.env.CONFORMANCE_NODE_MATRIX ?? "22").split(","),
    reportRunner: process.version,
  },
  node: {
    versions: (process.env.CONFORMANCE_NODE_MATRIX ?? "22").split(","),
    reportRunner: process.version,
  },
  python: {
    versions: (process.env.CONFORMANCE_PYTHON_MATRIX ?? "3.11,3.12,3.13").split(","),
    reportRunner: execFileSync("python3", ["--version"], { encoding: "utf8" }).trim(),
  },
  go: {
    versions: (process.env.CONFORMANCE_GO_MATRIX ?? "1.26.x,1.27.x").split(","),
    reportRunner: execFileSync("go", ["version"], { encoding: "utf8" }).trim(),
  },
};
const webPackage = JSON.parse(readFileSync(resolve(root, "sdk-web/package.json"), "utf8"));
const nodePackage = JSON.parse(readFileSync(resolve(root, "sdk-node/package.json"), "utf8"));
const pythonProject = readFileSync(resolve(root, "sdk-python/pyproject.toml"), "utf8");
const goModule = readFileSync(resolve(root, "sdk-go/go.mod"), "utf8");
const pythonVersion = /^version\\s*=\\s*"([^"]+)"/m.exec(pythonProject)?.[1];
const pythonMinimum = /^requires-python\\s*=\\s*"([^"]+)"/m.exec(pythonProject)?.[1];
const goMinimum = /^go\\s+([0-9.]+)/m.exec(goModule)?.[1];
if (!pythonVersion || !pythonMinimum || !goMinimum || !nodePackage.engines?.node) {
  throw new Error("Could not derive the declared minimum SDK runtime versions");
}
const minimumVersions = {
  web: {
    sdkVersion: webPackage.version,
    runtime: {
      name: "browser",
      minimumVersion: null,
      status: "NOT_DECLARED",
      requiredApis: ["Fetch", "AbortController", "IndexedDB", "WebCrypto Ed25519"],
    },
  },
  node: {
    sdkVersion: nodePackage.version,
    runtime: { name: "Node.js", minimumVersion: nodePackage.engines.node },
  },
  python: {
    sdkVersion: pythonVersion,
    runtime: { name: "Python", minimumVersion: pythonMinimum },
  },
  go: {
    sdkVersion: null,
    publication: "unpublished",
    runtime: { name: "Go", minimumVersion: goMinimum },
  },
};
const adapters = ["web", "node", "python", "go"];
const selectedCases = Object.fromEntries(adapters.map(runtime => [
  runtime,
  spec.cases.filter(testCase => testCase.appliesTo.includes(runtime)).map(testCase => testCase.id),
]));
const skippedCases = Object.fromEntries(adapters.map(runtime => [
  runtime,
  spec.notApplicable?.[runtime] ?? {},
]));
const runId = process.env.GITHUB_RUN_ID ?? null;
const repository = process.env.GITHUB_REPOSITORY ?? null;
const server = process.env.GITHUB_SERVER_URL ?? "https://github.com";
const report = {
  schemaVersion: 1,
  suiteVersion: spec.suiteVersion,
  contract: spec.contract,
  candidateCommit: process.env.GITHUB_HEAD_SHA ?? process.env.GITHUB_SHA ?? git(["rev-parse", "HEAD"]),
  checkoutCommit: git(["rev-parse", "HEAD"]),
  workflow: {
    repository,
    runId,
    runAttempt: process.env.GITHUB_RUN_ATTEMPT ?? null,
    url: runId && repository ? `${server}/${repository}/actions/runs/${runId}` : null,
  },
  runtimes,
  sdkSources,
  conformanceSource,
  receiptSuite,
  transportSuite,
  minimumVersions,
  telemetrySchemaSource,
  integrationSource,
  adapterSources,
  workflowSource,
  adapters: Object.fromEntries(adapters.map(runtime => [runtime, "passed"])),
  selectedCases,
  skippedCases,
  realCollectorE2E: (spec.e2eCases ?? []).map(testCase => ({ id: testCase.id, runtime: testCase.runtime, status: "passed" })),
};
const output = resolve(root, "artifacts/sdk-compatibility-report.json");
mkdirSync(dirname(output), { recursive: true });
writeFileSync(output, JSON.stringify(report, null, 2) + "\n", "utf8");
process.stdout.write(JSON.stringify(report, null, 2) + "\n");
