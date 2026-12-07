import assert from "node:assert/strict";
import { mkdtemp, readFile, readdir, rm, stat, writeFile } from "node:fs/promises";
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
      provenance: { kind: "operator_supplied", label: "office-baseline" },
    },
    collection_window: { start_epoch_ms: 1_700_000_000_000, stop_epoch_ms: 1_700_000_060_000 },
    timestamp_unit: "unix_ms",
    rtt_unit: "ms",
    packet_loss_unit: "ratio",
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
    assert.equal((await stat(first)).mode & 0o777, 0o600);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test("rejects unknown identifier and payload fields rather than exporting them", () => {
  const withProbeId = validPackage();
  withProbeId.rows[0].probe_id = 1234;
  assert.throws(() => validateMeasurementPackage(withProbeId), /unknown field.*probe_id/);

  const withAddress = validPackage();
  withAddress.source.source_ip = "192.0.2.10";
  assert.throws(() => validateMeasurementPackage(withAddress), /unknown field.*source_ip/);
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

  const badLoss = validPackage();
  badLoss.rows[0].packet_loss_rate = 1.1;
  assert.throws(() => validateMeasurementPackage(badLoss), /packet_loss_rate/);

  const badCount = validPackage();
  badCount.rows[0].sample_count = 0;
  assert.throws(() => validateMeasurementPackage(badCount), /sample_count/);

  const badUnit = validPackage();
  badUnit.rtt_unit = "seconds";
  assert.throws(() => validateMeasurementPackage(badUnit), /rtt_unit must be ms/);

  const badLabel = validPackage();
  badLabel.source.provenance.label = "192-0-2-10";
  assert.throws(() => validateMeasurementPackage(badLabel), /non-identifying lowercase slug/);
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
