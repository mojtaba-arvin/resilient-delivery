#!/usr/bin/env node
/**
 * Offline importer for operator-owned, already aggregated network measurements.
 * This module never fetches remote data and never sends package contents anywhere.
 */
import { createHash, randomUUID } from "node:crypto";
import { constants } from "node:fs";
import { link, lstat, open, unlink } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MAX_PACKAGE_BYTES = 4 * 1024 * 1024;
export const MAX_ROWS = 100_000;

const TARGET_IDENTITY_POLICY = "aggregate_only_no_target_identifiers";
const ALLOWED_VANTAGES = new Set(["home", "office", "lab", "cloud_region", "campus", "other"]);
const ROOT_REQUIRED = [
  "schema_version", "source", "collection_window", "timestamp_unit",
  "rtt_unit", "packet_loss_unit", "target_identity_policy", "rows",
];
const ROOT_ALLOWED = [...ROOT_REQUIRED, "integrity"];
const ROW_KEYS = [
  "timestamp_ms", "avg_rtt_ms", "min_rtt_ms", "max_rtt_ms",
  "packet_loss_rate", "sample_count",
];

function isRecord(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function exactKeys(value, required, allowed, label) {
  if (!isRecord(value)) throw new TypeError(`${label} must be an object`);
  const unknown = Object.keys(value).filter(key => !allowed.includes(key));
  const missing = required.filter(key => !Object.hasOwn(value, key));
  if (unknown.length) throw new TypeError(`${label} contains unknown field(s)`);
  if (missing.length) throw new TypeError(`${label} is missing required field(s): ${missing.join(", ")}`);
}

function finiteNumber(value, label, minimum, maximum = Number.POSITIVE_INFINITY) {
  if (typeof value !== "number" || !Number.isFinite(value) || value < minimum || value > maximum) {
    throw new TypeError(`${label} must be a finite number between ${minimum} and ${maximum}`);
  }
  return value;
}

function safeInteger(value, label, minimum = 0) {
  if (!Number.isSafeInteger(value) || value < minimum) {
    throw new TypeError(`${label} must be a safe integer >= ${minimum}`);
  }
  return value;
}

function sha256(value) {
  return createHash("sha256").update(value).digest("hex");
}


export function normalizeMeasurementPackage(input) {
  exactKeys(input, ROOT_REQUIRED, ROOT_ALLOWED, "package");
  if (input.schema_version !== 1) throw new TypeError("schema_version must equal 1");
  if (input.timestamp_unit !== "unix_ms") throw new TypeError("timestamp_unit must be unix_ms");
  if (input.rtt_unit !== "ms") throw new TypeError("rtt_unit must be ms");
  if (input.packet_loss_unit !== "ratio") throw new TypeError("packet_loss_unit must be ratio");
  if (input.target_identity_policy !== TARGET_IDENTITY_POLICY) {
    throw new TypeError(`target_identity_policy must equal ${TARGET_IDENTITY_POLICY}`);
  }

  exactKeys(
    input.source,
    ["classification", "measurement_method", "provenance"],
    ["classification", "measurement_method", "provenance"],
    "source",
  );
  if (input.source.classification !== "user_owned_aggregate") {
    throw new TypeError("source.classification must be user_owned_aggregate");
  }
  if (
    typeof input.source.measurement_method !== "string"
    || !/^[a-z][a-z0-9_-]{0,31}$/.test(input.source.measurement_method)
  ) {
    throw new TypeError("source.measurement_method must be a short lowercase method identifier");
  }
  exactKeys(
    input.source.provenance,
    ["kind", "label", "vantage"],
    ["kind", "label", "vantage"],
    "source.provenance",
  );
  if (input.source.provenance.kind !== "operator_supplied") {
    throw new TypeError("source.provenance.kind must be operator_supplied");
  }
  const label = input.source.provenance.label;
  if (typeof label !== "string" || !/^baseline-[a-z0-9]{1,16}$/.test(label)) {
    throw new TypeError("source.provenance.label must be a non-identifying baseline slug");
  }
  const vantage = input.source.provenance.vantage;
  if (!ALLOWED_VANTAGES.has(vantage)) {
    throw new TypeError("source.provenance.vantage must be a coarse supported category");
  }

  exactKeys(
    input.collection_window,
    ["start_epoch_ms", "stop_epoch_ms"],
    ["start_epoch_ms", "stop_epoch_ms"],
    "collection_window",
  );
  const start = safeInteger(input.collection_window.start_epoch_ms, "collection_window.start_epoch_ms");
  const stop = safeInteger(input.collection_window.stop_epoch_ms, "collection_window.stop_epoch_ms");
  if (stop <= start) throw new TypeError("collection_window must be increasing");

  if (!Array.isArray(input.rows) || input.rows.length < 1 || input.rows.length > MAX_ROWS) {
    throw new TypeError(`rows must contain between 1 and ${MAX_ROWS} observations`);
  }
  let previousTimestamp = -1;
  const rows = input.rows.map((row, index) => {
    exactKeys(row, ROW_KEYS, ROW_KEYS, `rows[${index}]`);
    const timestamp = safeInteger(row.timestamp_ms, `rows[${index}].timestamp_ms`);
    if (timestamp <= previousTimestamp) {
      throw new TypeError("row timestamps must be strictly increasing; duplicates are not allowed");
    }
    if (timestamp < start || timestamp > stop) {
      throw new TypeError(`rows[${index}].timestamp_ms is outside the declared collection window`);
    }
    previousTimestamp = timestamp;

    const average = finiteNumber(row.avg_rtt_ms, `rows[${index}].avg_rtt_ms`, 0);
    const minimum = finiteNumber(row.min_rtt_ms, `rows[${index}].min_rtt_ms`, 0);
    const maximum = finiteNumber(row.max_rtt_ms, `rows[${index}].max_rtt_ms`, 0);
    if (minimum > average || average > maximum) {
      throw new TypeError(`rows[${index}] must satisfy min_rtt_ms <= avg_rtt_ms <= max_rtt_ms`);
    }
    return {
      timestamp_ms: timestamp,
      avg_rtt_ms: average,
      min_rtt_ms: minimum,
      max_rtt_ms: maximum,
      packet_loss_rate: finiteNumber(row.packet_loss_rate, `rows[${index}].packet_loss_rate`, 0, 1),
      sample_count: safeInteger(row.sample_count, `rows[${index}].sample_count`, 1),
    };
  });

  return {
    schema_version: 1,
    source: {
      classification: "user_owned_aggregate",
      measurement_method: input.source.measurement_method,
      provenance: { kind: "operator_supplied", label, vantage },
    },
    collection_window: { start_epoch_ms: start, stop_epoch_ms: stop },
    timestamp_unit: "unix_ms",
    rtt_unit: "ms",
    packet_loss_unit: "ratio",
    target_identity_policy: TARGET_IDENTITY_POLICY,
    rows,
  };
}

function calculateIntegrity(payload) {
  const rowsJson = JSON.stringify(payload.rows);
  const packageJson = JSON.stringify(payload);
  return {
    algorithm: "sha256",
    rows_sha256: sha256(rowsJson),
    rows_size_bytes: Buffer.byteLength(rowsJson),
    package_sha256: sha256(packageJson),
  };
}

export function validateMeasurementPackage(input, { requireIntegrity = false } = {}) {
  const payload = normalizeMeasurementPackage(input);
  const expected = calculateIntegrity(payload);
  if (input.integrity === undefined) {
    if (requireIntegrity) throw new TypeError("package.integrity is required for validation");
  } else {
    const keys = ["algorithm", "rows_sha256", "rows_size_bytes", "package_sha256"];
    exactKeys(input.integrity, keys, keys, "package.integrity");
    if (input.integrity.algorithm !== "sha256") throw new TypeError("integrity.algorithm must be sha256");
    if (
      input.integrity.rows_sha256 !== expected.rows_sha256
      || input.integrity.rows_size_bytes !== expected.rows_size_bytes
      || input.integrity.package_sha256 !== expected.package_sha256
    ) {
      throw new TypeError("measurement package integrity check failed");
    }
  }
  return { ...payload, integrity: expected };
}

async function readJsonFile(inputPath) {
  let info;
  try {
    info = await lstat(inputPath);
  } catch {
    throw new Error("input file is unavailable");
  }
  if (info.isSymbolicLink() || !info.isFile()) {
    throw new TypeError("input must be a regular, non-symlink file");
  }
  if (info.size > MAX_PACKAGE_BYTES) {
    throw new RangeError(`input exceeds the ${MAX_PACKAGE_BYTES}-byte package limit`);
  }
  const flags = constants.O_RDONLY | (constants.O_NOFOLLOW ?? 0);
  let handle;
  try {
    handle = await open(inputPath, flags);
  } catch {
    throw new Error("input file is unavailable");
  }
  try {
    let current;
    try {
      current = await handle.stat();
    } catch {
      throw new Error("input file could not be inspected");
    }
    if (!current.isFile() || current.size > MAX_PACKAGE_BYTES) {
      throw new RangeError("input changed or exceeds the package size limit");
    }
    let text;
    try {
      text = await handle.readFile({ encoding: "utf8" });
    } catch {
      throw new Error("input file could not be read");
    }
    if (Buffer.byteLength(text) > MAX_PACKAGE_BYTES) {
      throw new RangeError("input exceeds the package size limit");
    }
    try {
      return JSON.parse(text);
    } catch {
      throw new TypeError("input is not valid JSON");
    }
  } finally {
    await handle.close().catch(() => {});
  }
}

async function writeNoReplace(outputPath, content) {
  const target = path.resolve(outputPath);
  const directory = path.dirname(target);
  const temporary = path.join(directory, `.${path.basename(target)}.${randomUUID()}.tmp`);
  try {
    let handle;
    try {
      handle = await open(temporary, "wx", 0o600);
    } catch {
      throw new Error("unable to create private staging file");
    }
    try {
      try {
        await handle.writeFile(content, "utf8");
        await handle.sync();
      } catch {
        throw new Error("unable to write private staging file");
      }
    } finally {
      await handle.close().catch(() => {});
    }
    try {
      await link(temporary, target);
    } catch (error) {
      if (error && error.code === "EEXIST") {
        throw new Error("output already exists; refusing to overwrite");
      }
      throw new Error("unable to publish output package");
    }
  } finally {
    await unlink(temporary).catch(() => {});
  }
}

function summaryOf(packageValue) {
  return {
    qualification: "descriptive_only",
    schema_version: packageValue.schema_version,
    source: {
      classification: packageValue.source.classification,
      measurement_method: packageValue.source.measurement_method,
      measurement_method_source: "operator_declared",
      provenance: packageValue.source.provenance,
    },
    measurement_method: packageValue.source.measurement_method,
    target_identity_policy: packageValue.target_identity_policy,
    row_count: packageValue.rows.length,
    collection_window: packageValue.collection_window,
    rows_sha256: packageValue.integrity.rows_sha256,
    package_sha256: packageValue.integrity.package_sha256,
    limitations: [
      "Describes only the supplied aggregate observations and declared collection window/method.",
      "Vantage and measurement method are operator-declared coarse metadata, not independently verified.",
      "Target and route identifiers are excluded; route/target coverage cannot be inferred.",
      "Does not prove SDK failover, retry correctness, idempotency, offline delivery, or collector durability.",
      "Does not establish production SLOs, availability, capacity, or representative network coverage.",
    ],
  };
}

export async function importMeasurementPackage(inputPath, outputPath) {
  if (typeof outputPath !== "string" || outputPath.length === 0) {
    throw new TypeError("an explicit output path is required");
  }
  const input = await readJsonFile(inputPath);
  const normalized = validateMeasurementPackage(input);
  const serialized = `${JSON.stringify(normalized, null, 2)}\n`;
  await writeNoReplace(outputPath, serialized);
  return summaryOf(normalized);
}

export async function validateMeasurementPackageFile(inputPath) {
  const input = await readJsonFile(inputPath);
  const normalized = validateMeasurementPackage(input, { requireIntegrity: true });
  return summaryOf(normalized);
}

function usage() {
  return [
    "Usage:",
    "  node scripts/network-measurement-package.mjs import <input.json> <output.json>",
    "  node scripts/network-measurement-package.mjs validate <package.json>",
  ].join("\n");
}

export async function runCli(args) {
  const [command, ...parameters] = args;
  if (command === "import" && parameters.length === 2) {
    return importMeasurementPackage(parameters[0], parameters[1]);
  }
  if (command === "validate" && parameters.length === 1) {
    return validateMeasurementPackageFile(parameters[0]);
  }
  throw new TypeError(usage());
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  runCli(process.argv.slice(2))
    .then(result => process.stdout.write(`${JSON.stringify(result, null, 2)}\n`))
    .catch(error => {
      process.stderr.write(`${error.message}\n`);
      process.exitCode = 1;
    });
}
