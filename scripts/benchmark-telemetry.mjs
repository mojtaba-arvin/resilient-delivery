#!/usr/bin/env node
import os from "node:os";
import { stat } from "node:fs/promises";
import { execFile as execFileCallback } from "node:child_process";
import { promisify } from "node:util";

const execFile = promisify(execFileCallback);

export function parseDockerStats(line) {
  let value;
  try { value = JSON.parse(line); } catch { throw new Error("docker stats returned invalid JSON"); }
  const memory = String(value.MemUsage ?? "").split("/")[0]?.trim();
  if (!value.CPUPerc || !memory) throw new Error("docker stats omitted CPU or memory usage");
  return { cpu_percent: Number.parseFloat(value.CPUPerc), memory_usage: memory, memory_percent: Number.parseFloat(value.MemPerc) };
}

export function parseProcessStats(output) {
  const match = String(output).trim().match(/^([0-9.]+)\s+([0-9]+)$/);
  if (!match) throw new Error("process metric source returned an unsupported ps format");
  return { cpu_percent: Number(match[1]), resident_memory_kib: Number(match[2]) };
}

export async function readMetricsSnapshot(url, token, fetchImpl = fetch) {
  const response = await fetchImpl(url, { headers: { authorization: `Bearer ${token}`, accept: "application/json" }, signal: AbortSignal.timeout(5000) });
  if (!response.ok) throw new Error(`authenticated collector metrics unavailable: HTTP ${response.status}`);
  const metrics = await response.json();
  const required = ["requests_total", "batches_committed_total", "events_committed_total", "rate_limited_total", "queue_rejected_total", "storage_errors_total", "queue_capacity", "queue_available"];
  for (const key of required) if (!Number.isFinite(metrics[key])) throw new Error(`collector metrics missing numeric field: ${key}`);
  return Object.fromEntries(required.map(key => [key, metrics[key]]));
}

export async function captureTelemetry({ metricsUrl, token, databasePath, pid, container, fetchImpl = fetch, exec = execFile, statFile = stat, now = () => new Date().toISOString() }) {
  if (!token || token.length < 32) throw new Error("telemetry capture requires a 32+ character collector token");
  if (!databasePath) throw new Error("database metric unavailable: set COLLECTOR_DATABASE_PATH or --database-path");
  if (!pid && !container) throw new Error("collector resource metric unavailable: supply --pid or --container");
  const databasePromise = container
    ? exec("docker", ["exec", container, "stat", "-c", "%s", databasePath]).then(result => {
        const size = Number(result.stdout.trim());
        if (!Number.isSafeInteger(size) || size < 0) throw new Error("container database stat returned an invalid size");
        return { size_bytes: size };
      }).catch(() => { throw new Error("database metric unavailable: cannot stat the configured database file in the collector container"); })
    : statFile(databasePath).then(value => ({ size_bytes: value.size })).catch(() => { throw new Error("database metric unavailable: cannot stat the configured database file"); });
  const [metrics, database, processStats, containerStats, imageId] = await Promise.all([
    readMetricsSnapshot(metricsUrl, token, fetchImpl),
    databasePromise,
    pid ? exec("ps", ["-o", "%cpu=", "-o", "rss=", "-p", String(pid)]).then(result => parseProcessStats(result.stdout)) : Promise.resolve(null),
    container ? exec("docker", ["stats", "--no-stream", "--format", "{{json .}}", container]).then(result => parseDockerStats(result.stdout.trim().split("\n")[0])) : Promise.resolve(null),
    container ? exec("docker", ["inspect", "--format", "{{.Image}}", container]).then(result => result.stdout.trim()) : Promise.resolve(null),
  ]);
  const host = { platform: os.platform(), release: os.release(), architecture: os.arch(), cpu_count: os.cpus().length, total_memory_bytes: os.totalmem(), free_memory_bytes: os.freemem(), load_average: os.loadavg() };
  return { captured_at: now(), host, collector: container ? { kind: "container", container, image_id: imageId, ...containerStats } : { kind: "process", pid: Number(pid), ...processStats, image_id: process.env.COLLECTOR_IMAGE_ID ?? null }, queue: { capacity: metrics.queue_capacity, available: metrics.queue_available, in_use: metrics.queue_capacity - metrics.queue_available, rejected_total: metrics.queue_rejected_total }, counters: metrics, storage: { location: "local-filesystem-path-redacted", size_bytes: database.size_bytes } };
}

export function telemetryDelta(before, after) {
  const delta = {};
  for (const key of ["requests_total", "batches_committed_total", "events_committed_total", "rate_limited_total", "queue_rejected_total", "storage_errors_total"]) delta[key] = after.counters[key] - before.counters[key];
  delta.database_growth_bytes = after.storage.size_bytes - before.storage.size_bytes;
  delta.queue = { capacity: after.queue.capacity, available_before: before.queue.available, available_after: after.queue.available, rejected: delta.queue_rejected_total };
  return delta;
}
