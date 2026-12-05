#!/usr/bin/env node
/**
 * Fetch and privacy-minimize public RIPE Atlas ping results.
 * Usage: node scripts/ripe-atlas-import.mjs <measurement-id> <start-epoch> <stop-epoch> [output.json]
 */

const API_ORIGIN = "https://atlas.ripe.net";
const MAX_PAGES = 100;

export function normalizeResults(results, measurementId, start, stop) {
  if (!Array.isArray(results)) throw new TypeError("RIPE Atlas results must be an array");
  const buckets = new Map();
  const seenProbeObservations = new Map();
  for (const result of results) {
    const timestamp = Number(result.timestamp);
    if ([result.avg, result.min, result.max].some(
      value => value === null || value === undefined || value === "",
    )) continue;
    const avg = Number(result.avg);
    const min = Number(result.min);
    const max = Number(result.max);
    const sent = Number(result.sent);
    const received = Number(result.rcvd);
    if (!Number.isInteger(timestamp) || timestamp < start || timestamp > stop) continue;
    if (![avg, min, max].every(value => Number.isFinite(value) && value >= 0)) continue;
    const lossRate = Number.isFinite(sent) && sent > 0 && Number.isFinite(received)
      ? Math.min(1, Math.max(0, (sent - received) / sent))
      : null;
    const probeId = result.prb_id;
    if (probeId !== undefined && probeId !== null && String(probeId) !== "") {
      const observationKey = `${timestamp}:${String(probeId)}`;
      const fingerprint = JSON.stringify([
        avg, min, max,
        Number.isFinite(sent) ? sent : null,
        Number.isFinite(received) ? received : null,
      ]);
      const previous = seenProbeObservations.get(observationKey);
      if (previous !== undefined) {
        if (previous !== fingerprint) {
          throw new Error("RIPE Atlas returned conflicting observations for one probe and timestamp");
        }
        continue;
      }
      seenProbeObservations.set(observationKey, fingerprint);
    }
    const bucket = buckets.get(timestamp) ?? {
      timestamp,
      avgRttTotal: 0,
      minRtt: Number.POSITIVE_INFINITY,
      maxRtt: 0,
      lossTotal: 0,
      lossSamples: 0,
      sampleCount: 0,
    };
    bucket.avgRttTotal += avg;
    bucket.minRtt = Math.min(bucket.minRtt, min);
    bucket.maxRtt = Math.max(bucket.maxRtt, max);
    if (lossRate !== null) {
      bucket.lossTotal += lossRate;
      bucket.lossSamples += 1;
    }
    bucket.sampleCount += 1;
    buckets.set(timestamp, bucket);
  }

  return {
    schema_version: 1,
    source: "RIPE Atlas public measurement results",
    source_url: `${API_ORIGIN}/api/v2/measurements/${measurementId}/results/`,
    measurement_id: measurementId,
    window: { start_epoch: start, stop_epoch: stop },
    privacy: {
      aggregation: "per timestamp across returned probes",
      omitted_fields: ["probe_id", "source_ip", "destination_ip", "raw_probe_metadata"],
    },
    rows: [...buckets.values()]
      .sort((a, b) => a.timestamp - b.timestamp)
      .map(bucket => ({
        timestamp: bucket.timestamp,
        avg_rtt_ms: bucket.avgRttTotal / bucket.sampleCount,
        min_rtt_ms: bucket.minRtt,
        max_rtt_ms: bucket.maxRtt,
        packet_loss_rate: bucket.lossSamples
          ? bucket.lossTotal / bucket.lossSamples
          : null,
        sample_count: bucket.sampleCount,
      })),
  };
}

export function buildResultsUrl(measurementId, start, stop) {
  if (!/^\d+$/.test(String(measurementId))) {
    throw new TypeError("measurement ID must be a positive integer");
  }
  if (!Number.isSafeInteger(start) || !Number.isSafeInteger(stop) || start < 0 || stop <= start) {
    throw new TypeError("start/stop must be valid increasing Unix epoch seconds");
  }
  const url = new URL(`/api/v2/measurements/${measurementId}/results/`, API_ORIGIN);
  url.searchParams.set("start", new Date(start * 1000).toISOString());
  url.searchParams.set("stop", new Date(stop * 1000).toISOString());
  url.searchParams.set("format", "json");
  url.searchParams.set("public_only", "1");
  return url;
}

export async function fetchMeasurement(
  measurementId,
  start,
  stop,
  fetcher = fetch,
  sleep = milliseconds => new Promise(resolve => setTimeout(resolve, milliseconds)),
) {
  const firstUrl = buildResultsUrl(measurementId, start, stop);
  const allResults = [];
  let nextUrl = firstUrl;
  for (let page = 0; nextUrl && page < MAX_PAGES; page += 1) {
    if (nextUrl.origin !== API_ORIGIN) {
      throw new Error("RIPE Atlas pagination URL escaped the canonical API origin");
    }
    let response;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      response = await fetcher(nextUrl);
      if (response.status !== 429 && response.status !== 503) break;
      if (attempt === 2) {
        throw new Error(`RIPE Atlas API remained rate-limited (HTTP ${response.status}) after 3 attempts`);
      }
      const retryAfter = Number(response.headers?.get?.("retry-after"));
      const delaySeconds = Number.isFinite(retryAfter) && retryAfter > 0
        ? Math.min(5, retryAfter)
        : 1;
      await sleep(delaySeconds * 1000);
    }
    if (!response.ok) {
      throw new Error(`RIPE Atlas API failed: HTTP ${response.status}`);
    }
    const payload = await response.json();
    if (Array.isArray(payload)) {
      for (const result of payload) allResults.push(result);
      nextUrl = null;
    } else {
      if (!Array.isArray(payload.results)) {
        throw new TypeError("RIPE Atlas response did not contain a results array");
      }
      for (const result of payload.results) allResults.push(result);
      nextUrl = payload.next ? new URL(payload.next, API_ORIGIN) : null;
      if (nextUrl && nextUrl.origin === API_ORIGIN) {
        const requiredParams = ["start", "stop", "format", "public_only"];
        const canonical = nextUrl.pathname === firstUrl.pathname
          && !nextUrl.username && !nextUrl.password && !nextUrl.hash
          && requiredParams.every(name => (
            nextUrl.searchParams.getAll(name).length === 1
            && nextUrl.searchParams.get(name) === firstUrl.searchParams.get(name)
          ));
        if (!canonical) {
          throw new Error("RIPE Atlas pagination URL is not canonical for the requested measurement");
        }
      }
    }
  }
  if (nextUrl) throw new Error(`RIPE Atlas pagination exceeded ${MAX_PAGES} pages`);
  return normalizeResults(allResults, String(measurementId), start, stop);
}

async function main(args) {
  const [measurementId, startText, stopText, outputPath] = args;
  const start = Number(startText);
  const stop = Number(stopText);
  const report = await fetchMeasurement(measurementId, start, stop);
  const serialized = JSON.stringify(report, null, 2) + "\n";
  if (outputPath) {
    const { writeFile } = await import("node:fs/promises");
    await writeFile(outputPath, serialized, { mode: 0o600 });
  } else {
    process.stdout.write(serialized);
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  if (process.argv.length < 5 || process.argv.length > 6) {
    process.stderr.write(
      "Usage: node scripts/ripe-atlas-import.mjs <measurement-id> <start-epoch> <stop-epoch> [output.json]\n",
    );
    process.exitCode = 2;
  } else {
    main(process.argv.slice(2)).catch(error => {
      process.stderr.write(`${error.message}\n`);
      process.exitCode = 1;
    });
  }
}
