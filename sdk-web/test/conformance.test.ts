import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { ResilientClient } from "../src/client.js";

const spec = JSON.parse(readFileSync(new URL("../../spec/conformance/v1/cases.json", import.meta.url), "utf8"));
const sharedCase = id => {
  const value = spec.cases.find(item => item.id === id);
  if (!value || !value.appliesTo.includes("web")) throw new Error("Missing Web conformance case: " + id);
  return value;
};

describe("shared delivery conformance v" + spec.suiteVersion + " (Web)", () => {
  it(sharedCase("origin.unlisted").title, async () => {
    const testCase = sharedCase("origin.unlisted");
    const fetch = vi.fn();
    const client = new ResilientClient({ primaryOrigin: "https://api.example.test", fetch });
    await expect(client.fetch(testCase.input.url)).rejects.toThrow("allowlist");
    expect(fetch).toHaveBeenCalledTimes(testCase.expected.maxNetworkCalls);
  });

  it(sharedCase("origin.remote_http").title, () => {
    const testCase = sharedCase("origin.remote_http");
    expect(() => new ResilientClient({ primaryOrigin: testCase.input.origin })).toThrow(/HTTPS/);
  });

  it(sharedCase("origin.loopback_http").title, () => {
    const testCase = sharedCase("origin.loopback_http");
    expect(() => new ResilientClient({ primaryOrigin: testCase.input.origin })).not.toThrow();
    expect(() => new ResilientClient({ primaryOrigin: testCase.input.ipv6LoopbackOrigin })).not.toThrow();
    expect(() => new ResilientClient({ primaryOrigin: testCase.input.alternateIPv4LoopbackOrigin })).not.toThrow();
  });

  it(sharedCase("retry.idempotent_methods").title, async () => {
    const testCase = sharedCase("retry.idempotent_methods");
    for (const method of testCase.input.methods) {
      const fetch = vi.fn()
        .mockResolvedValueOnce(new Response(null, { status: testCase.input.firstStatus }))
        .mockResolvedValueOnce(new Response(null, { status: testCase.expected.terminalStatus }));
      const client = new ResilientClient({
        primaryOrigin: "https://primary.example.test",
        fallbackOrigins: ["https://backup.example.test"],
        fetch,
        random: () => 0.5,
        sleep: async () => {},
      });
      const response = await client.fetch("/v1/items/1", { method });
      expect(response.status).toBe(testCase.expected.terminalStatus);
      expect(fetch).toHaveBeenCalledTimes(testCase.expected.attempts);
    }
  });

  it(sharedCase("retry.post_without_key").title, async () => {
    const testCase = sharedCase("retry.post_without_key");
    expect(testCase.runtimeExpectations.web.preflightReject).toBe(false);
    const fetch = vi.fn().mockResolvedValue(new Response(null, { status: testCase.input.firstStatus }));
    const client = new ResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch,
    });
    const response = await client.fetch("/v1/orders", {
      method: testCase.input.method,
      headers: { "Idempotency-Key": testCase.input.key },
      body: "{}",
    });
    expect(response.status).toBe(testCase.input.firstStatus);
    expect(fetch.mock.calls.length).toBe(testCase.runtimeExpectations.web.networkCalls);
  });

  it(sharedCase("retry.post_with_key").title, async () => {
    const testCase = sharedCase("retry.post_with_key");
    const fetch = vi.fn()
      .mockResolvedValueOnce(new Response(null, { status: testCase.input.firstStatus }))
      .mockResolvedValueOnce(new Response(null, { status: testCase.expected.terminalStatus }));
    const client = new ResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch,
      random: () => 0.5,
      sleep: async () => {},
    });
    const response = await client.fetch("/v1/orders", {
      method: testCase.input.method,
      headers: { "Idempotency-Key": testCase.input.key },
      body: testCase.input.body,
    });
    expect(response.status).toBe(testCase.expected.terminalStatus);
    expect(fetch).toHaveBeenCalledTimes(testCase.expected.attempts);
    const calls = fetch.mock.calls;
    expect(calls.map(call => call[1].headers.get("Idempotency-Key"))).toEqual([testCase.input.key, testCase.input.key]);
    expect(calls.map(call => call[1].body)).toEqual([testCase.input.body, testCase.input.body]);
  });

  it(sharedCase("retry.streaming_body").title, async () => {
    const testCase = sharedCase("retry.streaming_body");
    expect(testCase.runtimeExpectations.web.preflightReject).toBe(false);
    const fetch = vi.fn().mockResolvedValue(new Response(null, { status: testCase.input.firstStatus }));
    const client = new ResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch,
    });
    const body = new ReadableStream({ start(controller) { controller.close(); } });
    const response = await client.fetch("/v1/upload", {
      method: testCase.input.method,
      headers: { "Idempotency-Key": testCase.input.key },
      body,
    });
    expect(response.status).toBe(testCase.input.firstStatus);
    expect(fetch.mock.calls.length).toBe(testCase.runtimeExpectations.web.networkCalls);
  });

  it(sharedCase("timeout.per_attempt").title, async () => {
    const testCase = sharedCase("timeout.per_attempt");
    let calls = 0;
    const fetch = vi.fn((_url, init) => {
      calls += 1;
      if (calls === 1) {
        return new Promise((_resolve, reject) => {
          init.signal.addEventListener("abort", () => reject(init.signal.reason), { once: true });
        });
      }
      return Promise.resolve(new Response(null, { status: testCase.expected.terminalStatus }));
    });
    const client = new ResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      timeoutMs: testCase.input.timeoutMs,
      fetch,
      random: () => 0.5,
      sleep: async () => {},
    });
    const response = await client.fetch("/health");
    expect(response.status).toBe(testCase.expected.terminalStatus);
    expect(fetch).toHaveBeenCalledTimes(testCase.expected.attempts);
  });

  it(sharedCase("redirect.no_follow").title, async () => {
    const testCase = sharedCase("redirect.no_follow");
    const fetch = vi.fn().mockResolvedValue(new Response(null, {
      status: testCase.input.status,
      headers: { Location: testCase.input.location },
    }));
    const client = new ResilientClient({ primaryOrigin: "https://api.example.test", fetch });
    const response = await client.fetch("/private");
    expect(response.status).toBe(testCase.expected.terminalStatus);
    expect(fetch.mock.calls[0][1].redirect).toBe("error");
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it(sharedCase("cancel.caller").title, async () => {
    const testCase = sharedCase("cancel.caller");
    const controller = new AbortController();
    const fetch = vi.fn((_url, init) => new Promise((_resolve, reject) => {
      init.signal.addEventListener("abort", () => reject(init.signal.reason), { once: true });
    }));
    const client = new ResilientClient({
      primaryOrigin: "https://primary.example.test",
      fallbackOrigins: ["https://backup.example.test"],
      fetch,
    });
    const pending = client.fetch("/health", { signal: controller.signal });
    expect(fetch).toHaveBeenCalledTimes(1);
    controller.abort(new DOMException(testCase.input.cancelReason, "AbortError"));
    await expect(pending).rejects.toThrow(testCase.input.cancelReason);
    expect(fetch).toHaveBeenCalledTimes(testCase.expected.maxNetworkCalls);
  });

  it(sharedCase("telemetry.v1").title, async () => {
    const testCase = sharedCase("telemetry.v1");
    const onObservation = vi.fn();
    const fetch = vi.fn().mockResolvedValue(new Response(null, { status: 200 }));
    const disabled = new ResilientClient({ primaryOrigin: "https://api.example.test", fetch, onObservation });
    await disabled.fetch("/");
    expect(onObservation).not.toHaveBeenCalled();

    const enabled = new ResilientClient({
      primaryOrigin: "https://api.example.test",
      fetch,
      onObservation,
      telemetryConsent: true,
      now: (() => { let value = 0; return () => ++value; })(),
    });
    await enabled.fetch("/");
    const observation = onObservation.mock.calls[0][0];
    const allowed = new Set(testCase.expected.allowedFields);
    expect(Object.keys(observation).every(key => allowed.has(key))).toBe(true);
    expect(observation.schemaVersion).toBe(testCase.input.schemaVersion);
    expect(observation.routeIndex).toBeLessThanOrEqual(testCase.expected.maxRouteIndex);
    expect(observation.durationMs).toBeLessThanOrEqual(testCase.expected.maxDurationMs);
  });
});
