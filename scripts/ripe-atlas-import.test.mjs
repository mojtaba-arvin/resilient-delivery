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
    { timestamp: 99, avg: 12, min: 10, max: 15, sent: 10, rcvd: 10 },
    { timestamp: 150, avg: null, min: 10, max: 15, sent: 10, rcvd: 10 },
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

test("deduplicates repeated probe observations without retaining probe identifiers", () => {
  const report = normalizeResults([
    { timestamp: 100, avg: 20, min: 10, max: 30, sent: 10, rcvd: 8, prb_id: 123 },
    { timestamp: 100, avg: 20, min: 10, max: 30, sent: 10, rcvd: 8, prb_id: 123 },
    { timestamp: 100, avg: 40, min: 30, max: 50, sent: 10, rcvd: 10, prb_id: 456 },
  ], "1009", 100, 100);
  assert.deepEqual(report.rows[0], {
    timestamp: 100,
    avg_rtt_ms: 30,
    min_rtt_ms: 10,
    max_rtt_ms: 50,
    packet_loss_rate: 0.1,
    sample_count: 2,
  });
  assert.doesNotMatch(JSON.stringify(report), /prb_id|123|456/);
});

test("rejects conflicting duplicate probe observations", () => {
  assert.throws(() => normalizeResults([
    { timestamp: 100, avg: 20, min: 10, max: 30, sent: 10, rcvd: 8, prb_id: 123 },
    { timestamp: 100, avg: 21, min: 10, max: 30, sent: 10, rcvd: 8, prb_id: 123 },
  ], "1009", 100, 100), /conflicting observations/);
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

test("rejects a missing result collection and skips malformed observations", () => {
  assert.throws(() => normalizeResults(null, "12345", 100, 200), /must be an array/);
  const report = normalizeResults([
    { timestamp: 150, avg: 12, min: 10, max: 15, sent: 10, rcvd: 10 },
    { timestamp: 151, avg: "invalid", min: 10, max: 15, sent: 10, rcvd: 10 },
    { timestamp: 152, avg: null, min: 10, max: 15, sent: 10, rcvd: 10 },
  ], "12345", 100, 200);
  assert.equal(report.rows.length, 1);
  assert.equal(report.rows[0].timestamp, 150);
});

test("follows same-origin pagination and aggregates subsequent pages", async () => {
  let page = 0;
  const report = await fetchMeasurement("1009", 100, 200, async url => {
    page += 1;
    if (page === 1) {
      const next = new URL(url);
      next.searchParams.set("page", "2");
      return {
        ok: true,
        status: 200,
        json: async () => ({
          results: [{ timestamp: 150, avg: 10, min: 8, max: 12, sent: 4, rcvd: 4 }],
          next: next.toString(),
        }),
      };
    }
    assert.equal(url.origin, "https://atlas.ripe.net");
    return {
      ok: true,
      status: 200,
      json: async () => [
        { timestamp: 150, avg: 20, min: 18, max: 22, sent: 4, rcvd: 3 },
      ],
    };
  });
  assert.equal(page, 2);
  assert.equal(report.rows[0].avg_rtt_ms, 15);
  assert.equal(report.rows[0].sample_count, 2);
});

test("retries bounded RIPE Atlas 503 responses", async () => {
  let attempts = 0;
  const report = await fetchMeasurement(
    "1009",
    100,
    200,
    async () => {
      attempts += 1;
      if (attempts === 1) {
        return { ok: false, status: 503, headers: { get: () => null } };
      }
      return {
        ok: true,
        status: 200,
        json: async () => [
          { timestamp: 150, avg: 10, min: 8, max: 12, sent: 4, rcvd: 4 },
        ],
      };
    },
    async () => {},
  );
  assert.equal(attempts, 2);
  assert.equal(report.rows.length, 1);
});

test("rejects same-origin pagination links that change the measurement endpoint or window", async () => {
  await assert.rejects(
    fetchMeasurement("1009", 100, 200, async url => {
      const next = new URL(url);
      next.pathname = "/api/v2/measurements/9999/results/";
      next.searchParams.set("page", "2");
      return { ok: true, json: async () => ({ results: [], next: next.toString() }) };
    }),
    /pagination URL is not canonical/,
  );
  await assert.rejects(
    fetchMeasurement("1009", 100, 200, async url => {
      const next = new URL(url);
      next.searchParams.set("start", new Date(101_000).toISOString());
      next.searchParams.set("page", "2");
      return { ok: true, json: async () => ({ results: [], next: next.toString() }) };
    }),
    /pagination URL is not canonical/,
  );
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
