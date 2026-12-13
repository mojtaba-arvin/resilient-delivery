const RETRYABLE = new Set([408, 425, 429, 500, 502, 503, 504]);

function isLoopbackHost(hostname) {
  const host = (hostname.startsWith("[") && hostname.endsWith("]") ? hostname.slice(1, -1) : hostname).toLowerCase();
  if (host === "localhost" || host === "::1") return true;
  const octets = host.split(".");
  return octets.length === 4 && octets[0] === "127" &&
    octets.every(part => part.length > 0 && [...part].every(char => char >= "0" && char <= "9") && Number(part) <= 255);
}

function normalizeOrigin(value, name) {
  if (typeof value !== "string" && !(value instanceof URL)) {
    throw new TypeError(`${name} must be an absolute URL`);
  }

  let url;
  try {
    url = new URL(value);
  } catch {
    throw new TypeError(`${name} must be an absolute URL`);
  }

  if (url.username || url.password || url.pathname !== "/" || url.search || url.hash) {
    throw new TypeError(`${name} must contain only an origin, without credentials, path, query, or fragment`);
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new TypeError(`${name} must use HTTP or HTTPS`);
  }
  if (url.protocol !== "https:" && !isLoopbackHost(url.hostname)) {
    throw new TypeError("Remote origins must use HTTPS; HTTP is allowed only for loopback development");
  }
  return url.origin;
}

export function createResilientClient(options) {
  if (!options || typeof options !== "object" || Array.isArray(options)) {
    throw new TypeError("Client options are required");
  }
  const fallbackOrigins = options.fallbackOrigins ?? [];
  if (!Array.isArray(fallbackOrigins)) {
    throw new TypeError("fallbackOrigins must be an array");
  }

  const origins = [...new Set([
    normalizeOrigin(options.primaryOrigin, "primaryOrigin"),
    ...fallbackOrigins.map((value, index) => normalizeOrigin(value, `fallbackOrigins[${index}]`)),
  ])];
  const fetchImpl = options.fetch ?? globalThis.fetch;
  if (typeof fetchImpl !== "function") throw new TypeError("A Fetch implementation is required");

  const configuredMaxAttempts = options.maxAttempts ?? origins.length;
  if (!Number.isInteger(configuredMaxAttempts) || configuredMaxAttempts < 1) {
    throw new TypeError("maxAttempts must be a positive integer");
  }
  const requestedAttempts = Math.min(configuredMaxAttempts, origins.length);

  const configuredTimeoutMs = options.timeoutMs ?? 5000;
  if (!Number.isFinite(configuredTimeoutMs) || configuredTimeoutMs <= 0) {
    throw new TypeError("timeoutMs must be a positive finite number");
  }
  const timeoutMs = Math.max(100, Math.min(configuredTimeoutMs, 60000));

  return async function resilientFetch(path, init = {}) {
    if (typeof path !== "string" && !(path instanceof URL)) {
      throw new TypeError("Request path must be a string or URL");
    }
    if (!init || typeof init !== "object" || Array.isArray(init)) {
      throw new TypeError("Request init must be an object");
    }
    if (init.method !== undefined && typeof init.method !== "string") {
      throw new TypeError("Request method must be a string");
    }

    const method = (init.method ?? "GET").toUpperCase();
    const headers = new Headers(init.headers);
    const idempotencyKey = headers.get("idempotency-key");
    const safe = ["GET", "HEAD", "OPTIONS", "PUT", "DELETE"].includes(method) ||
      (idempotencyKey !== null && idempotencyKey.trim().length > 0);
    if (!safe && requestedAttempts > 1) {
      throw new TypeError("Retries for non-idempotent requests require a non-empty Idempotency-Key");
    }

    const body = init.body;
    const replayableBody = body == null || typeof body === "string" ||
      body instanceof URLSearchParams || body instanceof Blob ||
      body instanceof ArrayBuffer || ArrayBuffer.isView(body);
    if (!replayableBody && requestedAttempts > 1) {
      throw new TypeError("Retrying streaming request bodies is not supported");
    }
    const attempts = replayableBody ? requestedAttempts : 1;
    let lastError;
    for (let index = 0; index < attempts; index += 1) {
      const origin = origins[index];
      const target = new URL(path, origin);
      if (target.origin !== origin) throw new TypeError("Request path escaped configured origin");
      if (target.username || target.password) throw new TypeError("Request URL credentials are not allowed");

      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(new Error("request deadline exceeded")), timeoutMs);
      try {
        const response = await fetchImpl(target, {
          ...init,
          method,
          headers,
          signal: init.signal ? AbortSignal.any([init.signal, controller.signal]) : controller.signal,
          redirect: "error",
        });
        if (!RETRYABLE.has(response.status) || index === attempts - 1) return response;
        lastError = new Error(`retryable HTTP status ${response.status}`);
      } catch (error) {
        lastError = error;
        if (init.signal?.aborted || index === attempts - 1) throw error;
      } finally {
        clearTimeout(timer);
      }
      await new Promise(resolve => setTimeout(resolve, Math.min(100 * (2 ** index), 1000)));
    }
    throw lastError ?? new Error("request failed");
  };
}
