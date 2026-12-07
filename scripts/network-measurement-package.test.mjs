import assert from "node:assert/strict";
import { mkdtemp, readFile, readdir, rm, stat, symlink, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import test from "node:test";

import {
  MAX_PACKAGE_BYTES,
  importMeasurementPackage,
  validateMeasurementPackage,
  validateMeasurementPackageFile,
} from "./network-measurement-package.mjs";

const script = fileURLToPath(new URL("./network-measurement-package.mjs", import.meta.url));

function validPackage() {
  return {
    schema_version: 1,
    source: {
      classification: "user_owned_aggregate",
      measurement_method: "icmp_ping",
      provenance: { kind: "operator_supplied", label: "baseline-01", vantage: "office" },
    },
    collection_window: { start_epoch_ms: 1_700_000_000_000, stop_epoch_ms: 1_700_000_060_000 },
    timestamp_unit: "unix_ms",
    rtt_unit: "ms",
    packet_loss_unit: "ratio",
    target_identity_policy: "aggregate_only_no_target_identifiers",
    rows: [
      {
        timestamp_ms: 1_700_000_000_000,
        avg_rtt_ms: 12.5,
        min_rtt_ms: 10,
        max_rtt_ms: 15,
        packet_loss_rate: 0.02,
        sample_count: 50,
      },
      {
        timestamp_ms: 1_700_000_030_000,
        avg_rtt_ms: 14,
        min_rtt_ms: 11,
        max_rtt_ms: 18,
        packet_loss_rate: 0,
        sample_count: 50,
      },
    ],
  };
}

async function temporaryDirectory() {
  return mkdtemp(path.join(os.tmpdir(), "resilient-measurements-"));
}

test("imports an offline package deterministically and validates its content digests", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "input.json");
    const first = path.join(directory, "first.normalized.json");
    const second = path.join(directory, "second.normalized.json");
    await writeFile(input, JSON.stringify(validPackage()));

    const firstSummary = await importMeasurementPackage(input, first);
    const secondSummary = await importMeasurementPackage(input, second);
    const normalized = JSON.parse(await readFile(first, "utf8"));
    const validation = await validateMeasurementPackageFile(first);

    assert.equal(firstSummary.qualification, "descriptive_only");
    assert.equal(firstSummary.package_sha256, secondSummary.package_sha256);
    assert.equal(firstSummary.package_sha256, validation.package_sha256);
    assert.equal(normalized.integrity.algorithm, "sha256");
    assert.equal(normalized.integrity.rows_size_bytes, Buffer.byteLength(JSON.stringify(normalized.rows)));
    assert.equal(normalized.source.provenance.vantage, "office");
    assert.equal(normalized.source.provenance.label, "baseline-01");
    assert.equal(normalized.target_identity_policy, "aggregate_only_no_target_identifiers");
    assert.equal(firstSummary.source.measurement_method_source, "operator_declared");
    assert.equal(firstSummary.source.provenance.vantage, "office");
    assert.equal(firstSummary.target_identity_policy, "aggregate_only_no_target_identifiers");
    assert.ok(firstSummary.limitations.some(item => item.includes("route/target coverage cannot be inferred")));
    assert.equal((await stat(first)).mode & 0o777, 0o600);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("rejects identifier, endpoint, credential, and arbitrary payload fields without echoing their names", () => {
  const cases = [
    ["row", "probe_id", 1234],
    ["source", "source_ip", "192.0.2.10"],
    ["source", "private_hostname", "db.internal"],
    ["source", "target_url", "https://private.example"],
    ["source", "api_key", "secret-value"],
    ["row", "payload", { customer_id: "private" }],
  ];
  for (const [location, key, value] of cases) {
    const candidate = validPackage();
    if (location === "row") candidate.rows[0][key] = value;
    else candidate.source[key] = value;
    assert.throws(
      () => validateMeasurementPackage(candidate),
      error => error instanceof TypeError
        && /unknown field/.test(error.message)
        && !error.message.includes(key)
        && !error.message.includes(String(value)),
    );
  }
});

test("rejects malformed, duplicate, non-monotonic, and out-of-window timestamps", () => {
  const duplicate = validPackage();
  duplicate.rows[1].timestamp_ms = duplicate.rows[0].timestamp_ms;
  assert.throws(() => validateMeasurementPackage(duplicate), /strictly increasing/);

  const outside = validPackage();
  outside.rows[0].timestamp_ms -= 1;
  assert.throws(() => validateMeasurementPackage(outside), /outside the declared collection window/);

  const invalidWindow = validPackage();
  invalidWindow.collection_window.stop_epoch_ms = invalidWindow.collection_window.start_epoch_ms;
  assert.throws(() => validateMeasurementPackage(invalidWindow), /must be increasing/);
});

test("rejects invalid RTT ordering, loss ratios, sample counts, units, and provenance labels", () => {
  const badRtt = validPackage();
  badRtt.rows[0].min_rtt_ms = 20;
  assert.throws(() => validateMeasurementPackage(badRtt), /min_rtt_ms <= avg_rtt_ms/);

  const negativeRtt = validPackage();
  negativeRtt.rows[0].min_rtt_ms = -1;
  assert.throws(() => validateMeasurementPackage(negativeRtt), /finite number/);

  const nonFiniteRtt = validPackage();
  nonFiniteRtt.rows[0].avg_rtt_ms = Number.POSITIVE_INFINITY;
  assert.throws(() => validateMeasurementPackage(nonFiniteRtt), /finite number/);

  const badLoss = validPackage();
  badLoss.rows[0].packet_loss_rate = 1.1;
  assert.throws(() => validateMeasurementPackage(badLoss), /packet_loss_rate/);

  const badCount = validPackage();
  badCount.rows[0].sample_count = 0;
  assert.throws(() => validateMeasurementPackage(badCount), /sample_count/);

  const fractionalCount = validPackage();
  fractionalCount.rows[0].sample_count = 1.5;
  assert.throws(() => validateMeasurementPackage(fractionalCount), /sample_count/);

  const badUnit = validPackage();
  badUnit.rtt_unit = "seconds";
  assert.throws(() => validateMeasurementPackage(badUnit), /rtt_unit must be ms/);

  const badLabel = validPackage();
  badLabel.source.provenance.label = "prod-db-01";
  assert.throws(() => validateMeasurementPackage(badLabel), /non-identifying baseline slug/);

  const addressLabel = validPackage();
  addressLabel.source.provenance.label = "192.0.2.10";
  assert.throws(() => validateMeasurementPackage(addressLabel), /non-identifying baseline slug/);

  const missingProvenance = validPackage();
  delete missingProvenance.source.provenance;
  assert.throws(() => validateMeasurementPackage(missingProvenance), /source\.provenance must be an object/);

  const missingVantage = validPackage();
  delete missingVantage.source.provenance.vantage;
  assert.throws(() => validateMeasurementPackage(missingVantage), /missing required field/);

  const badVantage = validPackage();
  badVantage.source.provenance.vantage = "prod-db-01";
  assert.throws(() => validateMeasurementPackage(badVantage), /coarse supported category/);

  const badTargetPolicy = validPackage();
  badTargetPolicy.target_identity_policy = "include-target-identifiers";
  assert.throws(() => validateMeasurementPackage(badTargetPolicy), /target_identity_policy must equal/);

  const missingTargetPolicy = validPackage();
  delete missingTargetPolicy.target_identity_policy;
  assert.throws(() => validateMeasurementPackage(missingTargetPolicy), /missing required field/);
});

test("rejects missing or mismatched integrity during package validation", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "input.json");
    const output = path.join(directory, "normalized.json");
    await writeFile(input, JSON.stringify(validPackage()));
    await importMeasurementPackage(input, output);
    const sealed = JSON.parse(await readFile(output, "utf8"));
    sealed.integrity.rows_sha256 = "0".repeat(64);
    await writeFile(input, JSON.stringify(sealed));
    await assert.rejects(validateMeasurementPackageFile(input), /integrity check failed/);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("refuses to overwrite an existing output and removes staging files", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "input.json");
    const output = path.join(directory, "existing.json");
    await writeFile(input, JSON.stringify(validPackage()));
    await writeFile(output, "preserve-me");
    await assert.rejects(importMeasurementPackage(input, output), /refusing to overwrite/);
    assert.equal(await readFile(output, "utf8"), "preserve-me");
    assert.deepEqual((await readdir(directory)).filter(name => name.endsWith(".tmp")), []);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("rejects oversized package files before parsing", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "oversized.json");
    await writeFile(input, Buffer.alloc(MAX_PACKAGE_BYTES + 1, 0x20));
    await assert.rejects(importMeasurementPackage(input, path.join(directory, "out.json")), /package limit/);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("rejects malformed JSON without echoing the local input path", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "private-hostname-secret.json");
    await writeFile(input, "{");
    const result = spawnSync(
      process.execPath,
      [script, "validate", input],
      { encoding: "utf8" },
    );
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /input is not valid JSON/);
    assert.equal(result.stderr.includes(directory), false);
    assert.equal(result.stderr.includes("private-hostname-secret"), false);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("rejects symlink input files", async () => {
  const directory = await temporaryDirectory();
  try {
    const target = path.join(directory, "real.json");
    const linkPath = path.join(directory, "linked.json");
    await writeFile(target, JSON.stringify(validPackage()));
    await symlink(target, linkPath);
    await assert.rejects(validateMeasurementPackageFile(linkPath), /regular, non-symlink file/);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("CLI filesystem failures never echo private input or output paths", async () => {
  const directory = await temporaryDirectory();
  try {
    const privateDirectory = path.join(directory, "private-hostname-secret");
    const missingInput = path.join(privateDirectory, "missing.json");
    const missingResult = spawnSync(
      process.execPath,
      [script, "import", missingInput, path.join(privateDirectory, "result.json")],
      { encoding: "utf8" },
    );
    assert.notEqual(missingResult.status, 0);
    assert.equal(missingResult.stderr.includes(directory), false);
    assert.equal(missingResult.stderr.includes("private-hostname-secret"), false);
    assert.equal(missingResult.stderr.includes("missing.json"), false);

    const input = path.join(directory, "valid.json");
    await writeFile(input, JSON.stringify(validPackage()));
    const outputResult = spawnSync(
      process.execPath,
      [script, "import", input, path.join(privateDirectory, "result.json")],
      { encoding: "utf8" },
    );
    assert.notEqual(outputResult.status, 0);
    assert.equal(outputResult.stderr.includes(directory), false);
    assert.equal(outputResult.stderr.includes("private-hostname-secret"), false);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("the command-line import and validate workflow runs offline", async () => {
  const directory = await temporaryDirectory();
  try {
    const input = path.join(directory, "input.json");
    const output = path.join(directory, "normalized.json");
    await writeFile(input, JSON.stringify(validPackage()));

    const imported = spawnSync(process.execPath, [script, "import", input, output], { encoding: "utf8" });
    assert.equal(imported.status, 0, imported.stderr);
    const validated = spawnSync(process.execPath, [script, "validate", output], { encoding: "utf8" });
    assert.equal(validated.status, 0, validated.stderr);
    assert.equal(JSON.parse(validated.stdout).qualification, "descriptive_only");
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
