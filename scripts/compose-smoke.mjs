import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { randomUUID } from "node:crypto";
import { setTimeout as delay } from "node:timers/promises";
import { redactSecret } from "./compose-smoke-diagnostics.mjs";

const execFileAsync = promisify(execFile);
const root = process.cwd();
const project = `resilient-smoke-${process.pid}-${randomUUID().slice(0, 8)}`;
const hostPort = Number(process.env.COLLECTOR_HOST_PORT ?? 18080);
const dashboardPort = Number(process.env.DASHBOARD_HOST_PORT ?? 18081);
const token = process.env.COLLECTOR_BEARER_TOKEN ?? "local-compose-smoke-token-not-a-secret-0123456789";
if (token.length < 32) throw new Error("COLLECTOR_BEARER_TOKEN must contain at least 32 characters");
if (!Number.isInteger(hostPort) || hostPort < 1024 || hostPort > 65535) {
  throw new Error("COLLECTOR_HOST_PORT must be an available TCP port between 1024 and 65535");
}
if (!Number.isInteger(dashboardPort) || dashboardPort < 1024 || dashboardPort > 65535 || dashboardPort === hostPort) {
  throw new Error("DASHBOARD_HOST_PORT must be an available TCP port between 1024 and 65535 and differ from COLLECTOR_HOST_PORT");
}

const env = {
  ...process.env,
  COLLECTOR_BEARER_TOKEN: token,
  COLLECTOR_HOST_PORT: String(hostPort),
  DASHBOARD_HOST_PORT: String(dashboardPort),
  COLLECTOR_DOMAIN: process.env.COLLECTOR_DOMAIN ?? "localhost",
};

async function composeWithTimeout(timeout, ...args) {
  return execFileAsync("docker", ["compose", "--project-name", project, "--file", "compose.yaml", ...args], {
    cwd: root,
    env,
    timeout,
    maxBuffer: 2 * 1024 * 1024,
  });
}

async function compose(...args) {
  return composeWithTimeout(180_000, ...args);
}

function redactOutput(value) {
  return redactSecret(value, token);
}

async function collectDiagnostics() {
  const commands = [
    ["docker compose ps --all", ["ps", "--all"]],
    ["docker compose logs --no-color --tail 200 collector", ["logs", "--no-color", "--tail", "200", "collector"]],
    ["docker compose logs --no-color --tail 200 dashboard", ["logs", "--no-color", "--tail", "200", "dashboard"]],
  ];
  for (const [label, args] of commands) {
    try {
      const result = await composeWithTimeout(15_000, ...args);
      const output = [result.stdout, result.stderr].filter(Boolean).join("\n");
      process.stderr.write(`\n--- ${label} ---\n${redactOutput(output || "(no output)")}\n`);
    } catch (diagnosticError) {
      const output = [diagnosticError.stdout, diagnosticError.stderr, diagnosticError.message]
        .filter(Boolean)
        .join("\n");
      process.stderr.write(`\n--- ${label} failed ---\n${redactOutput(output)}\n`);
    }
  }
}

async function request(path, { method = "GET", body, authenticated = true, idempotencyKey } = {}) {
  const headers = {};
  if (authenticated) headers.Authorization = `Bearer ${token}`;
  if (body !== undefined) headers["Content-Type"] = "application/json";
  if (idempotencyKey) headers["Idempotency-Key"] = idempotencyKey;
  return fetch(`http://127.0.0.1:${hostPort}${path}`, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(5_000),
  });
}

async function dashboardRequest(path, { authenticated = true } = {}) {
  const headers = {};
  if (authenticated) headers.Authorization = `Bearer ${token}`;
  return fetch(`http://127.0.0.1:${dashboardPort}${path}`, {
    headers,
    signal: AbortSignal.timeout(5_000),
  });
}

async function waitHealthy() {
  const deadline = Date.now() + 60_000;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const response = await request("/healthz", { authenticated: false });
      if (response.status === 204) return;
      lastError = new Error(`health endpoint returned HTTP ${response.status}`);
    } catch (error) {
      lastError = error;
    }
    await delay(1_000);
  }
  throw new Error(`collector did not become healthy within 60 seconds: ${lastError?.message ?? "unknown error"}`);
}

async function waitDashboard() {
  const deadline = Date.now() + 60_000;
  let lastError;
  while (Date.now() < deadline) {
    try {
      const response = await dashboardRequest("/", { authenticated: false });
      if (response.status === 200) {
        const html = await response.text();
        if (html.includes("Resilient Delivery / Collector") && html.includes('value="/metrics"')) return;
      }
      lastError = new Error(`dashboard returned HTTP ${response.status} or unexpected HTML`);
    } catch (error) {
      lastError = error;
    }
    await delay(1_000);
  }
  throw new Error(`dashboard did not become ready within 60 seconds: ${lastError?.message ?? "unknown error"}`);
}

function assertStatus(response, expected, label) {
  if (response.status !== expected) {
    throw new Error(`${label}: expected HTTP ${expected}, received ${response.status}`);
  }
}

const key = `compose-smoke-${randomUUID()}`;
const batch = {
  schemaVersion: 1,
  events: [{ schemaVersion: 1, routeIndex: 1, outcome: "success", durationMs: 17, status: 200 }],
};
const conflictingBatch = {
  schemaVersion: 1,
  events: [{ schemaVersion: 1, routeIndex: 1, outcome: "success", durationMs: 18, status: 200 }],
};

try {
  const upArgs = ["up", "-d"];
  if (process.env.COMPOSE_SMOKE_NO_BUILD === "1") upArgs.push("--no-build");
  else upArgs.push("--build");
  upArgs.push("collector", "dashboard");
  await compose(...upArgs);
  await waitHealthy();
  await waitDashboard();
  assertStatus(await request("/readyz", { authenticated: false }), 204, "collector readiness");

  const published = (await compose("port", "collector", "8080")).stdout.trim();
  if (!published.startsWith("127.0.0.1:")) {
    throw new Error(`collector port must be loopback-only; Compose published ${published}`);
  }

  const publishedDashboard = (await compose("port", "dashboard", "8080")).stdout.trim();
  if (!publishedDashboard.startsWith("127.0.0.1:")) {
    throw new Error(`dashboard port must be loopback-only; Compose published ${publishedDashboard}`);
  }
  const unauthenticatedDashboardMetrics = await dashboardRequest("/metrics", { authenticated: false });
  assertStatus(unauthenticatedDashboardMetrics, 401, "dashboard metrics authentication");
  await unauthenticatedDashboardMetrics.arrayBuffer();
  const dashboardMetricsResponse = await dashboardRequest("/metrics");
  if (dashboardMetricsResponse.status !== 200) {
    const proxyBody = await dashboardMetricsResponse.clone().text();
    const directMetrics = await request("/metrics");
    const directBody = await directMetrics.clone().text();
    throw new Error(`same-origin authenticated dashboard metrics: expected HTTP 200, received ${dashboardMetricsResponse.status}; proxy body=${proxyBody}; direct collector HTTP ${directMetrics.status} body=${directBody}`);
  }
  const dashboardMetrics = await dashboardMetricsResponse.json();
  if (!Number.isInteger(dashboardMetrics.queue_capacity) || !Number.isInteger(dashboardMetrics.queue_available)) {
    throw new Error("dashboard metrics proxy returned an unexpected metrics document");
  }

  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: batch, authenticated: false }), 401, "unauthenticated ingestion");
  assertStatus(await request("/metrics", { authenticated: false }), 401, "unauthenticated metrics");

  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: batch, idempotencyKey: key }), 202, "first committed batch");
  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: batch, idempotencyKey: key }), 202, "idempotent replay");
  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: conflictingBatch, idempotencyKey: key }), 409, "conflicting idempotency payload");

  const metricsResponse = await request("/metrics");
  assertStatus(metricsResponse, 200, "authenticated metrics");
  const metrics = await metricsResponse.json();
  if (metrics.batches_committed_total !== 1 || metrics.batches_deduplicated_total !== 1 || metrics.idempotency_conflicts_total !== 1) {
    throw new Error(`unexpected collector metrics before restart: ${JSON.stringify(metrics)}`);
  }

  await compose("restart", "collector");
  await waitHealthy();
  assertStatus(await request("/readyz", { authenticated: false }), 204, "collector readiness after restart");
  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: conflictingBatch, idempotencyKey: key }), 409, "persisted idempotency receipt after restart");

  // A graceful restart does not exercise DuckDB crash recovery. Kill only this
  // uniquely named smoke-test container, then start it against the same volume.
  await compose("kill", "--signal", "SIGKILL", "collector");
  await compose("start", "collector");
  await waitHealthy();
  assertStatus(await request("/readyz", { authenticated: false }), 204, "collector readiness after abrupt stop");
  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: batch, idempotencyKey: key }), 202, "idempotent replay after abrupt stop");
  assertStatus(await request("/v1/telemetry/batches", { method: "POST", body: conflictingBatch, idempotencyKey: key }), 409, "persisted idempotency receipt after abrupt stop");

  process.stdout.write(JSON.stringify({
    result: "passed",
    project,
    hostBinding: published,
    dashboardBinding: publishedDashboard,
    checks: ["health", "readiness", "loopback-only collector port", "loopback-only dashboard port", "dashboard static page", "same-origin authenticated metrics proxy", "ingestion authentication", "metrics authentication", "commit acknowledgement", "idempotent replay", "conflict rejection", "receipt persistence after graceful restart", "readiness after graceful restart", "SIGKILL abrupt-stop recovery", "idempotent replay after abrupt stop", "conflict rejection after abrupt stop"],
  }, null, 2) + "\n");
} catch (error) {
  if (error && typeof error === "object" && typeof error.message === "string") {
    error.message = redactOutput(error.message);
  }
  process.stderr.write(`Compose smoke failed; collecting sanitized diagnostics for project ${project} before cleanup.\n`);
  await collectDiagnostics();
  throw error;
} finally {
  await compose("down", "--volumes", "--remove-orphans").catch(() => {});
}
