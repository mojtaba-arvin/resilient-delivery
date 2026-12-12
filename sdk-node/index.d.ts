export interface ResilientClientOptions {
  /** Primary service origin. Must not contain a path, query, fragment, or credentials. */
  primaryOrigin: string | URL;
  /** Explicit fallback origins, tried in the order supplied. */
  fallbackOrigins?: readonly (string | URL)[];
  /** Maximum attempts; capped at the number of unique configured origins. Defaults to that count. */
  maxAttempts?: number;
  /** Per-attempt deadline in milliseconds. Defaults to 5000 and is clamped to 100–60000. */
  timeoutMs?: number;
  /** Optional Fetch-compatible implementation. Defaults to globalThis.fetch. */
  fetch?: typeof globalThis.fetch;
}

export type ResilientFetch = (
  path: string | URL,
  init?: RequestInit,
) => Promise<Response>;

/**
 * Creates a Fetch-compatible client that tries only the explicitly configured
 * origins. Retries are limited to GET/HEAD/OPTIONS or requests with a non-empty
 * Idempotency-Key. Streaming request bodies are not replayed.
 */
export declare function createResilientClient(
  options: ResilientClientOptions,
): ResilientFetch;
