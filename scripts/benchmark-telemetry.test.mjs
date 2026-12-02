import { test } from "node:test";
import assert from "node:assert/strict";
import { captureTelemetry, parseDockerStats, parseProcessStats, readMetricsSnapshot, telemetryDelta } from "./benchmark-telemetry.mjs";

const metrics = { requests_total: 4, batches_committed_total: 3, events_committed_total: 3, rate_limited_total: 1, queue_rejected_total: 0, storage_errors_total: 0, queue_capacity: 256, queue_available: 250 };
const response = value => ({ ok: true, json: async () => value });

test("parses Docker and process resource snapshots", () => {
  assert.deepEqual(parseDockerStats(JSON.stringify({ CPUPerc: "2.50%", MemUsage: "12MiB / 1GiB", MemPerc: "1.17%" })), { cpu_percent: 2.5, memory_usage: "12MiB", memory_percent: 1.17 });
  assert.deepEqual(parseProcessStats("1.25 2048"), { cpu_percent: 1.25, resident_memory_kib: 2048 });
  assert.throws(() => parseProcessStats("unsupported"), /unsupported ps format/);
  assert.throws(() => parseDockerStats("{}"), /omitted CPU or memory/);
});

test("rejects unavailable metrics endpoints and incomplete schemas", async () => {
  await assert.rejects(readMetricsSnapshot("http://collector/metrics", "x".repeat(32), async () => ({ ok: false, status: 503 })), /HTTP 503/);
  await assert.rejects(readMetricsSnapshot("http://collector/metrics", "x".repeat(32), async () => response({ queue_capacity: 2 })), /missing numeric field/);
});

test("captures authenticated metrics, process resources and database size without serializing credentials", async () => {
  const token = "test-bearer-token-that-must-not-appear";
  const result = await captureTelemetry({
    metricsUrl: "http://collector/metrics", token, databasePath: "/Users/alice/private-lab/collector.duckdb", pid: 123,
    fetchImpl: async (_url, options) => { assert.equal(options.headers.authorization, "Bearer " + token); return response(metrics); },
    exec: async (command, args) => {
      assert.equal(command, "ps");
      assert.deepEqual(args, ["-o", "%cpu=", "-o", "rss=", "-p", "123"]);
      return { stdout: "2.5 4096" };
    },
    statFile: async () => ({ size: 8192 }),
    now: () => "2026-12-02T00:00:00.000Z",
  });
  assert.equal(result.collector.cpu_percent, 2.5);
  assert.equal(result.collector.resident_memory_kib, 4096);
  assert.equal(result.storage.size_bytes, 8192);
  assert.equal(result.storage.location, "local-filesystem-path-redacted");
  assert.equal(JSON.stringify(result).includes("/Users/alice/private-lab"), false);
  assert.equal(JSON.stringify(result).includes("collector.duckdb"), false);
  assert.equal(result.queue.in_use, 6);
  assert.equal(JSON.stringify(result).includes(token), false);
});

test("fails explicitly for missing database and missing resource source", async () => {
  const common = { metricsUrl: "http://collector/metrics", token: "x".repeat(32), fetchImpl: async () => response(metrics) };
  await assert.rejects(captureTelemetry({ ...common, pid: 123, databasePath: "/Users/alice/private-lab/missing.duckdb", statFile: async () => { throw new Error("ENOENT"); } }), error => {
    assert.match(error.message, /database metric unavailable/);
    assert.equal(error.message.includes("/Users/alice/private-lab"), false);
    assert.equal(error.message.includes("missing.duckdb"), false);
    return true;
  });
  await assert.rejects(captureTelemetry({ ...common, databasePath: "/db", statFile: async () => ({ size: 1 }) }), /supply --pid or --container/);
});

test("computes per-trial counter and database-growth deltas", () => {
  const before = { counters: metrics, storage: { size_bytes: 100 }, queue: { capacity: 256, available: 250 } };
  const after = { counters: { ...metrics, requests_total: 9, batches_committed_total: 7, events_committed_total: 8, rate_limited_total: 2 }, storage: { size_bytes: 180 }, queue: { capacity: 256, available: 240 } };
  const delta = telemetryDelta(before, after);
  assert.equal(delta.requests_total, 5);
  assert.equal(delta.events_committed_total, 5);
  assert.equal(delta.database_growth_bytes, 80);
  assert.equal(delta.queue.available_after, 240);
});
