import { test } from "node:test";
import assert from "node:assert/strict";
import {
  buildResultsUrl,
  fetchMeasurement,
  normalizeResults,
} from "./ripe-atlas-import.mjs";

test("normalizes public measurements and aggregates without persistent probe identifiers", () => {
  const report = normalizeResults([
    { timestamp: 100, avg: 20, min: 10, max: 30, sent: 10, rcvd: 8, prb_id: 123, from: "192.0.2.1" },
    { timestamp: 100, avg: 40, min: 30, max: 50, sent: 10, rcvd: 10, prb_id: 456, from: "198.51.100.2" },
    { timestamp: 101, avg: 15, min: 10, max: 20, sent: 10, rcvd: 10 },
  ], "12345", 100, 101);

  assert.equal(report.rows.length, 2);
  assert.deepEqual(report.rows[0], {
    timestamp: 100,
    avg_rtt_ms: 30,
    min_rtt_ms: 10,
    max_rtt_ms: 50,
    packet_loss_rate: 0.1,
    sample_count: 2,
  });
  const serialized = JSON.stringify(report);
  assert.doesNotMatch(serialized, /prb_id|192\.0\.2\.1|198\.51\.100\.2/);
  assert.deepEqual(report.privacy.omitted_fields, [
    "probe_id", "source_ip", "destination_ip", "raw_probe_metadata",
  ]);
});

test("rejects malformed measurement IDs and time windows", () => {
  assert.throws(() => buildResultsUrl("abc", 100, 200), /measurement ID/);
  assert.throws(() => buildResultsUrl("123", 200, 100), /increasing/);
});

test("fetches public results through canonical API and normalizes response", async () => {
  let requested;
  const report = await fetchMeasurement("12345", 100, 200, async url => {
    requested = url;
    return {
      ok: true,
      json: async () => [
        { timestamp: 150, avg: 12, min: 8, max: 18, sent: 4, rcvd: 4, prb_id: 987, from: "203.0.113.8" },
      ],
    };
  });
  assert.equal(requested.origin, "https://atlas.ripe.net");
  assert.equal(requested.searchParams.get("start"), new Date(100_000).toISOString());
  assert.equal(requested.searchParams.get("public_only"), "1");
  assert.equal(report.rows[0].avg_rtt_ms, 12);
  assert.equal(JSON.stringify(report).includes("203.0.113.8"), false);
});

test("retries bounded RIPE Atlas 429 responses using Retry-After", async () => {
  let attempts = 0;
  const delays = [];
  const report = await fetchMeasurement(
    "1009",
    100,
    200,
    async () => {
      attempts += 1;
      if (attempts === 1) {
        return {
          ok: false,
          status: 429,
          headers: { get: name => name === "retry-after" ? "2" : null },
        };
      }
      return {
        ok: true,
        status: 200,
        json: async () => [
          { timestamp: 150, avg: 10, min: 8, max: 12, sent: 4, rcvd: 4 },
        ],
      };
    },
    async milliseconds => delays.push(milliseconds),
  );
  assert.equal(attempts, 2);
  assert.deepEqual(delays, [2000]);
  assert.equal(report.rows.length, 1);
});

test("fails with a bounded diagnostic after repeated RIPE Atlas throttling", async () => {
  let attempts = 0;
  await assert.rejects(
    fetchMeasurement(
      "1009",
      100,
      200,
      async () => {
        attempts += 1;
        return { ok: false, status: 429, headers: { get: () => "1" } };
      },
      async () => {},
    ),
    /remained rate-limited.*3 attempts/,
  );
  assert.equal(attempts, 3);
});

test("rejects pagination links outside RIPE Atlas origin", async () => {
  await assert.rejects(
    fetchMeasurement("12345", 100, 200, async () => ({
      ok: true,
      json: async () => ({ results: [], next: "https://example.com/steal" }),
    })),
    /escaped the canonical API origin/,
  );
});
