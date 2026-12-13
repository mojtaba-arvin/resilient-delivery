import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createResilientClient } from "./index.mjs";

const spec = JSON.parse(readFileSync(new URL("../spec/conformance/v1/cases.json", import.meta.url), "utf8"));
const sharedCase = id => {
  const value = spec.cases.find(item => item.id === id);
  if (!value || !value.appliesTo.includes("node")) throw new Error("Missing Node conformance case: " + id);
  return value;
};

test(sharedCase("origin.unlisted").title, async () => {
  const testCase = sharedCase("origin.unlisted");
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fetch: async () => { calls += 1; return new Response(); },
  });
  await assert.rejects(client(testCase.input.url), /escaped configured origin/);
  assert.equal(calls, testCase.expected.maxNetworkCalls);
});

test(sharedCase("origin.remote_http").title, () => {
  const testCase = sharedCase("origin.remote_http");
  assert.throws(() => createResilientClient({ primaryOrigin: testCase.input.origin }), /HTTPS/);
});

test(sharedCase("origin.loopback_http").title, () => {
  const testCase = sharedCase("origin.loopback_http");
  assert.doesNotThrow(() => createResilientClient({ primaryOrigin: testCase.input.origin }));
  assert.doesNotThrow(() => createResilientClient({ primaryOrigin: testCase.input.ipv6LoopbackOrigin }));
  assert.doesNotThrow(() => createResilientClient({ primaryOrigin: testCase.input.alternateIPv4LoopbackOrigin }));
});

test(sharedCase("retry.idempotent_methods").title, async () => {
  const testCase = sharedCase("retry.idempotent_methods");
  for (const method of testCase.input.methods) {
    const seen = [];
    const client = createResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch: async (_url, init) => {
        seen.push(init.method);
        return new Response(null, { status: seen.length === 1 ? testCase.input.firstStatus : testCase.expected.terminalStatus });
      },
      timeoutMs: 500,
    });
    const response = await client("/v1/items/1", { method });
    assert.equal(response.status, testCase.expected.terminalStatus);
    assert.deepEqual(seen, [method, method]);
  }
});

test(sharedCase("retry.post_without_key").title, async () => {
  const testCase = sharedCase("retry.post_without_key");
  assert.equal(testCase.runtimeExpectations.node.preflightReject, true);
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => { calls += 1; return new Response(null, { status: testCase.input.firstStatus }); },
  });
  await assert.rejects(client("/v1/orders", {
    method: testCase.input.method,
    headers: { "Idempotency-Key": testCase.input.key },
    body: "{}",
  }), /Idempotency-Key/);
  assert.equal(calls, testCase.runtimeExpectations.node.networkCalls);
});

test(sharedCase("retry.post_with_key").title, async () => {
  const testCase = sharedCase("retry.post_with_key");
  const calls = [];
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async (url, init) => {
      calls.push({ url: new URL(url).origin, key: new Headers(init.headers).get("Idempotency-Key"), body: init.body });
      return new Response(null, { status: calls.length === 1 ? testCase.input.firstStatus : testCase.expected.terminalStatus });
    },
    timeoutMs: 500,
  });
  const response = await client("/v1/orders", {
    method: testCase.input.method,
    headers: { "Idempotency-Key": testCase.input.key },
    body: testCase.input.body,
  });
  assert.equal(response.status, testCase.expected.terminalStatus);
  assert.equal(calls.length, testCase.expected.attempts);
  assert.deepEqual(calls.map(call => call.key), [testCase.input.key, testCase.input.key]);
  assert.deepEqual(calls.map(call => call.body), [testCase.input.body, testCase.input.body]);
});

test(sharedCase("retry.streaming_body").title, async () => {
  const testCase = sharedCase("retry.streaming_body");
  assert.equal(testCase.runtimeExpectations.node.preflightReject, true);
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async () => { calls += 1; return new Response(null, { status: testCase.input.firstStatus }); },
  });
  const body = new ReadableStream({ start(controller) { controller.close(); } });
  await assert.rejects(client("/v1/upload", {
    method: testCase.input.method,
    headers: { "Idempotency-Key": testCase.input.key },
    body,
  }), /streaming request bodies/);
  assert.equal(calls, testCase.runtimeExpectations.node.networkCalls);
});

test(sharedCase("timeout.per_attempt").title, async () => {
  const testCase = sharedCase("timeout.per_attempt");
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    timeoutMs: testCase.input.timeoutMs,
    fetch: async (_url, init) => {
      calls += 1;
      if (calls === 1) {
        return new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => reject(init.signal.reason), { once: true });
        });
      }
      return new Response(null, { status: testCase.expected.terminalStatus });
    },
  });
  const response = await client("/health");
  assert.equal(response.status, testCase.expected.terminalStatus);
  assert.equal(calls, testCase.expected.attempts);
});

test(sharedCase("redirect.no_follow").title, async () => {
  const testCase = sharedCase("redirect.no_follow");
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://api.example.test",
    fetch: async (_url, init) => {
      calls += 1;
      assert.equal(init.redirect, "error");
      return new Response(null, { status: testCase.input.status, headers: { Location: testCase.input.location } });
    },
  });
  const response = await client("/private");
  assert.equal(response.status, testCase.expected.terminalStatus);
  assert.equal(calls, 1);
});

test(sharedCase("cancel.caller").title, async () => {
  const testCase = sharedCase("cancel.caller");
  const controller = new AbortController();
  let calls = 0;
  const client = createResilientClient({
    primaryOrigin: "https://primary.example.test",
    fallbackOrigins: ["https://backup.example.test"],
    fetch: async (_url, init) => {
      calls += 1;
      return new Promise((_resolve, reject) => {
        init.signal.addEventListener("abort", () => reject(init.signal.reason), { once: true });
      });
    },
  });
  const pending = client("/health", { signal: controller.signal });
  controller.abort(new DOMException(testCase.input.cancelReason, "AbortError"));
  await assert.rejects(pending, /caller cancelled/);
  assert.equal(calls, testCase.expected.maxNetworkCalls);
});
