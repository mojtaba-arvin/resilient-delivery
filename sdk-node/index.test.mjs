import { readFileSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";
import { createResilientClient } from "./index.mjs";

const transportSuite = JSON.parse(readFileSync(new URL("../spec/conformance/v1.2/transport.json", import.meta.url), "utf8"));

test("fails over across only explicitly configured origins", async () => {
  const seen = [];
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async url => {
      seen.push(new URL(url).origin);
      return new Response("ok", { status: seen.length === 1 ? 503 : 200 });
    },
    timeoutMs: 500,
  });
  const response = await client("/v1/items");
  assert.equal(response.status, 200);
  assert.deepEqual(seen, ["https://api.example.test", "https://backup.example.test"]);
});

test("does not retry unsafe requests without an idempotency key", async () => {
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => new Response(null, { status: 503 }),
  });
  await assert.rejects(client("/v1/orders", { method: "POST", body: "{}" }), /Idempotency-Key/);
});

test("rejects a path that attempts to escape the configured origin", async () => {
  const client = createResilientClient({ primaryOrigin: "https://api.example.test", fetch: async () => new Response() });
  await assert.rejects(client("https://attacker.example/collect"), /escaped configured origin/);
});

test("returns a terminal application response without failover", async () => {
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => { calls += 1; return new Response(null, { status: 400 }); },
  });
  assert.equal((await client("/v1/items")).status, 400);
  assert.equal(calls, 1);
});

test("refuses retries for streaming request bodies", async () => {
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => new Response(null, { status: 503 }),
  });
  const body = new ReadableStream({ start() {} });
  await assert.rejects(
    client("/v1/upload", { method: "POST", headers: { "Idempotency-Key": "upload-1" }, body }),
    /streaming request bodies/,
  );
});


test("retries PUT and DELETE as idempotent methods", async () => {
  for (const method of ["PUT", "DELETE"]) {
    const seen = [];
    const client = createResilientClient({
      primaryOrigin: "https://api.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch: async (_url, init) => {
        seen.push(init.method);
        return new Response(null, { status: seen.length === 1 ? 503 : 200 });
      },
      timeoutMs: 500,
    });
    const response = await client("/v1/items/1", { method });
    assert.equal(response.status, 200);
    assert.deepEqual(seen, [method, method]);
  }
});

test("rejects remote HTTP origins and accepts loopback HTTP", () => {
  assert.throws(() => createResilientClient({
    primaryOrigin: "http://api.example.test",
    fetch: async () => new Response(),
  }), /HTTPS/);
  assert.doesNotThrow(() => createResilientClient({
    primaryOrigin: "http://127.0.0.1:8080",
    fetch: async () => new Response(),
  }));
  assert.doesNotThrow(() => createResilientClient({
    primaryOrigin: "http://[::1]:8080",
    fetch: async () => new Response(),
  }));
});

test("rejects empty idempotency keys before unsafe retry", async () => {
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => { calls += 1; return new Response(null, { status: 503 }); },
  });
  await assert.rejects(client("/v1/orders", {
    method: "POST",
    headers: { "Idempotency-Key": "   " },
    body: "{}",
  }), /Idempotency-Key/);
  assert.equal(calls, 0);
});

test("uses the shared v1.2 retryable HTTP status matrix", async () => {
  for (const status of transportSuite.transport.retryableHttpStatuses) {
    const seen = [];
    const client = createResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      maxAttempts: transportSuite.transport.attempts,
      fetch: async url => {
        seen.push(new URL(url).origin);
        return new Response(null, {
          status: seen.length === 1 ? status : transportSuite.transport.successStatus,
        });
      },
      timeoutMs: 500,
    });
    const response = await client("/v1/conformance");
    assert.equal(response.status, transportSuite.transport.successStatus, `HTTP ${status}`);
    assert.deepEqual(seen, ["https://primary.example.test", "https://backup.example.test"], `HTTP ${status} failover`);
  }
});

test("does not fail over for shared v1.2 terminal HTTP statuses", async () => {
  for (const status of transportSuite.transport.terminalHttpStatuses) {
    const seen = [];
    const client = createResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      maxAttempts: transportSuite.transport.attempts,
      fetch: async url => {
        seen.push(new URL(url).origin);
        return new Response(null, { status });
      },
      timeoutMs: 500,
    });
    const response = await client("/v1/conformance");
    assert.equal(response.status, status, `HTTP ${status}`);
    assert.deepEqual(seen, ["https://primary.example.test"], `HTTP ${status} terminal`);
  }
});

test("replays idempotent POST requests for every shared v1.2 retryable status", async () => {
  for (const status of transportSuite.transport.retryableHttpStatuses) {
    const seen = [];
    const client = createResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      maxAttempts: transportSuite.transport.attempts,
      fetch: async url => {
        seen.push(new URL(url).origin);
        return new Response(null, {
          status: seen.length === 1 ? status : transportSuite.transport.successStatus,
        });
      },
      timeoutMs: 500,
    });
    const response = await client("/v1/conformance", {
      method: "POST",
      headers: { "Idempotency-Key": transportSuite.transport.idempotencyKey },
      body: "{}",
    });
    assert.equal(response.status, transportSuite.transport.successStatus, `POST HTTP ${status}`);
    assert.deepEqual(seen, ["https://primary.example.test", "https://backup.example.test"], `POST HTTP ${status} replay`);
  }
});


test("preserves W3C trace context across retry attempts", async () => {
  const trace = transportSuite.transport.traceContext;
  const seen = [];
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    maxAttempts: transportSuite.transport.attempts,
    fetch: async (url, init) => {
      seen.push({
        origin: new URL(url).origin,
        headers: new Headers(init?.headers),
      });
      return new Response(null, {
        status: seen.length === 1 ? 503 : transportSuite.transport.successStatus,
      });
    },
    timeoutMs: 500,
  });
  const response = await client("/v1/conformance", {
    headers: {
      traceparent: trace.traceparent,
      tracestate: trace.tracestate,
      "x-correlation-id": transportSuite.transport.correlationId,
    },
  });
  assert.equal(response.status, transportSuite.transport.successStatus);
  assert.equal(seen.length, 2);
  for (const attempt of seen) {
    assert.equal(attempt.headers.get("traceparent"), trace.traceparent);
    assert.equal(attempt.headers.get("tracestate"), trace.tracestate);
    assert.equal(attempt.headers.get("x-correlation-id"), transportSuite.transport.correlationId);
  }
});
