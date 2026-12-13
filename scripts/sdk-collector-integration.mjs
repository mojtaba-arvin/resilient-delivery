import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { ResilientClient } from "../sdk-web/dist/index.js";
import { createResilientClient } from "../sdk-node/index.mjs";

const conformanceSpec = JSON.parse(readFileSync(new URL("../spec/conformance/v1/cases.json", import.meta.url), "utf8"));
const replayCase = conformanceSpec.e2eCases.find(item => item.id === "collector.idempotency");
if (!replayCase) throw new Error("Missing real-collector idempotency conformance case");

const token = process.env.COLLECTOR_BEARER_TOKEN;
if (typeof token !== "string" || token.length < 32) {
  throw new Error("COLLECTOR_BEARER_TOKEN must contain at least 32 characters");
}

const collectorEndpoint = new URL(
  process.env.COLLECTOR_URL ?? "http://127.0.0.1:8080/v1/telemetry/batches",
);
const collectorOrigin = collectorEndpoint.origin;
const proxyOrigin = new URL(process.env.TOXIPROXY_URL ?? "http://127.0.0.1:18082").origin;
const adminOrigin = new URL(process.env.TOXIPROXY_ADMIN_URL ?? "http://127.0.0.1:8475");
const upstream = process.env.TOXIPROXY_UPSTREAM ?? "collector:8080";
const proxyName = "sdk-collector-e2e";
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

async function adminRequest(path, init = {}) {
  const response = await fetch(new URL(path, adminOrigin), {
    ...init,
    headers: { "content-type": "application/json", ...(init.headers ?? {}) },
  });
  const body = await response.text();
  if (!response.ok) {
    throw new Error("Toxiproxy API " + path + " returned " + response.status + ": " + body);
  }
  return body ? JSON.parse(body) : null;
}

async function waitForAdmin() {
  for (let attempt = 0; attempt < 40; attempt++) {
    try {
      const response = await fetch(new URL("/proxies", adminOrigin));
      if (response.ok) return;
    } catch {
      // The container may still be starting.
    }
    await delay(250);
  }
  throw new Error("Toxiproxy admin API did not become ready");
}

async function collectorMetrics() {
  const response = await fetch(new URL("/metrics", collectorOrigin), {
    headers: { authorization: "Bearer " + token },
  });
  assert.equal(response.status, 200);
  return response.json();
}

async function removeFault() {
  await adminRequest("/proxies/" + proxyName + "/toxics/slow-downstream", {
    method: "DELETE",
  }).catch(() => {});
}

async function removeProxy() {
  await removeFault();
  await adminRequest("/proxies/" + proxyName, { method: "DELETE" }).catch(() => {});
}

await waitForAdmin();
await adminRequest("/proxies", {
  method: "POST",
  body: JSON.stringify({
    name: proxyName,
    listen: "0.0.0.0:18082",
    upstream,
    enabled: true,
  }),
});
try {
  await adminRequest("/proxies/" + proxyName + "/toxics", {
    method: "POST",
    body: JSON.stringify({
      name: "slow-downstream",
      type: "latency",
      stream: "downstream",
      toxicity: 1,
      attributes: { latency: 2000, jitter: 0 },
    }),
  });

  const before = await collectorMetrics();
  const payload = JSON.stringify({
    schemaVersion: 1,
    events: [{ schemaVersion: 1, routeIndex: 3, outcome: "success", durationMs: replayCase.input.eventDurationMs, status: 200 }],
  });

  const webObservations = [];
  const webClient = new ResilientClient({
    primaryOrigin: proxyOrigin,
    fallbackOrigins: [collectorOrigin],
    maxAttempts: 2,
    timeoutMs: 500,
    retryBaseDelayMs: 1,
    retryMaxDelayMs: 1,
    random: () => 0.5,
    sleep: async () => {},
    telemetryConsent: true,
    onObservation: observation => webObservations.push(observation),
  });
  const webIdempotencyKey = replayCase.input.keyPrefix + randomUUID();
  const webResponse = await webClient.fetch(new URL(collectorEndpoint.pathname, proxyOrigin), {
    method: "POST",
    headers: {
      authorization: "Bearer " + token,
      "content-type": "application/json",
      "idempotency-key": webIdempotencyKey,
    },
    body: payload,
  });
  assert.equal(webResponse.status, replayCase.expected.firstStatus);
  assert.deepEqual(webObservations.map(event => event.outcome), replayCase.expected.failoverOutcomes);
  assert.deepEqual(webObservations.map(event => event.routeIndex), replayCase.expected.failoverRouteIndices);
  assert.ok(webObservations.every(event =>
    Number.isInteger(event.durationMs) && event.durationMs >= 0 && event.durationMs <= replayCase.expected.maxObservationDurationMs
  ));

  const nodeClient = createResilientClient({
    primaryOrigin: proxyOrigin,
    fallbackOrigins: [collectorOrigin],
    maxAttempts: 2,
    timeoutMs: 500,
  });
  const nodeIdempotencyKey = "node-sdk-" + randomUUID();
  const nodeResponse = await nodeClient(collectorEndpoint.pathname, {
    method: "POST",
    headers: {
      authorization: "Bearer " + token,
      "content-type": "application/json",
      "idempotency-key": nodeIdempotencyKey,
    },
    body: payload,
  });
  assert.equal(nodeResponse.status, replayCase.expected.firstStatus);

  const conflictingPayload = JSON.stringify({
    schemaVersion: 1,
    events: [{ schemaVersion: 1, routeIndex: 3, outcome: "success", durationMs: replayCase.input.conflictingDurationMs, status: 200 }],
  });
  const conflictObservations = [];
  const conflictClient = new ResilientClient({
    primaryOrigin: proxyOrigin,
    fallbackOrigins: [collectorOrigin],
    maxAttempts: 2,
    timeoutMs: 500,
    retryBaseDelayMs: 1,
    retryMaxDelayMs: 1,
    random: () => 0.5,
    sleep: async () => {},
    telemetryConsent: true,
    onObservation: observation => conflictObservations.push(observation),
  });
  const conflictResponse = await conflictClient.fetch(new URL(collectorEndpoint.pathname, proxyOrigin), {
    method: replayCase.input.method,
    headers: {
      authorization: "Bearer " + token,
      "content-type": "application/json",
      "idempotency-key": webIdempotencyKey,
    },
    body: conflictingPayload,
  });
  assert.equal(conflictResponse.status, replayCase.expected.conflictStatus);
  assert.deepEqual(conflictObservations.map(event => event.outcome), replayCase.expected.conflictOutcomes);
  assert.deepEqual(conflictObservations.map(event => event.routeIndex), replayCase.expected.conflictRouteIndices);
  assert.equal(
    conflictObservations.filter(event => event.status === replayCase.expected.conflictStatus).length,
    replayCase.expected.conflictAttempts,
  );

  await removeFault();
  const duplicateClient = new ResilientClient({
    primaryOrigin: collectorOrigin,
    fallbackOrigins: [proxyOrigin],
    maxAttempts: 2,
    timeoutMs: 500,
    random: () => 0.5,
    sleep: async () => {},
  });
  const duplicateResponse = await duplicateClient.fetch(collectorEndpoint, {
    method: replayCase.input.method,
    headers: {
      authorization: "Bearer " + token,
      "content-type": "application/json",
      "idempotency-key": webIdempotencyKey,
    },
    body: payload,
  });
  assert.equal(duplicateResponse.status, replayCase.expected.duplicateStatus);

  const observationResponse = await fetch(collectorEndpoint, {
    method: "POST",
    headers: {
      authorization: "Bearer " + token,
      "content-type": "application/json",
      "idempotency-key": "web-sdk-observations-" + randomUUID(),
    },
    body: JSON.stringify({ schemaVersion: 1, events: webObservations }),
  });
  assert.equal(observationResponse.status, replayCase.expected.observationStatus);

  const after = await collectorMetrics();
  const delta = {
    committed: after.batches_committed_total - before.batches_committed_total,
    deduplicated: after.batches_deduplicated_total - before.batches_deduplicated_total,
    events: after.events_committed_total - before.events_committed_total,
    conflicts: after.idempotency_conflicts_total - before.idempotency_conflicts_total,
  };
  assert.deepEqual(delta, replayCase.expected.metricsDelta);

  process.stdout.write(JSON.stringify({
    scenario: "web-and-node-sdk-through-toxiproxy-to-real-collector",
    webSdk: { status: webResponse.status, observations: webObservations },
    nodeSdk: { status: nodeResponse.status },
    realCollectorReplay: {
      duplicateStatus: duplicateResponse.status,
      conflictStatus: conflictResponse.status,
      conflictOutcomes: conflictObservations.map(event => event.outcome),
      conflictAttempts: conflictObservations.filter(event => event.status === replayCase.expected.conflictStatus).length,
    },
    collectorDelta: delta,
  }, null, 2) + "\n");
} finally {
  await removeProxy();
}
