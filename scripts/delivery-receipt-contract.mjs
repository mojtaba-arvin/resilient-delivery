const STATES = new Set(["queued", "attempted", "accepted", "delivered", "failed", "expired"]);
const TERMINAL = new Set(["delivered", "failed", "expired"]);
const IDENTIFIER = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$/;
const TRACEPARENT = /^00-(?!0{32}-)[0-9a-f]{32}-(?!0{16}-)[0-9a-f]{16}-0[01]$/;
const FAILURE_CATEGORIES = new Set(["transport", "authentication", "authorization", "validation", "throttling", "storage", "consumer", "expiry", "unknown"]);
const FAILURE_CODE = /^[A-Z][A-Z0-9_]{0,63}$/;
const REQUIRED = ["schema_version", "revision", "operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref", "status", "created_at", "updated_at", "expires_at", "attempt_count", "retry_count"];
const ALLOWED = new Set([...REQUIRED, "correlation_id", "traceparent", "tracestate", "failure"]);
const IMMUTABLE = ["schema_version", "operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref", "created_at", "expires_at", "correlation_id", "traceparent", "tracestate"];

function assert(condition, message) {
  if (!condition) throw new TypeError(message);
}

function validTimestamp(value) {
  return typeof value === "string" && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/.test(value) && Number.isFinite(Date.parse(value));
}

export function validateTracestate(value) {
  assert(typeof value === "string" && value.length <= 512, "invalid tracestate length");
  if (value === "") return value;
  const members = value.split(",");
  assert(members.length <= 32, "tracestate exceeds 32 members");
  const keys = new Set();
  const keyPattern = /^(?:[a-z][a-z0-9_*\\/-]{0,255}|[a-z0-9][a-z0-9_*\\/-]{0,240}@[a-z][a-z0-9_*\\/-]{0,13})$/;
  const valuePattern = /^[\\x20-\\x2B\\x2D-\\x3C\\x3E-\\x7E]{0,255}[\\x21-\\x2B\\x2D-\\x3C\\x3E-\\x7E]$/;
  for (const raw of members) {
    const member = raw.replace(/^[ \\t]+|[ \\t]+$/g, "");
    if (member === "") continue;
    const separator = member.indexOf("=");
    assert(separator > 0 && separator === member.lastIndexOf("="), "invalid tracestate member");
    const key = member.slice(0, separator);
    const entryValue = member.slice(separator + 1);
    assert(keyPattern.test(key), "invalid tracestate key");
    assert(!keys.has(key), "duplicate tracestate key");
    assert(entryValue.length >= 1 && entryValue.length <= 256 && valuePattern.test(entryValue), "invalid tracestate value");
    keys.add(key);
  }
  return value;
}
export function validateTracestate(value) {
  assert(typeof value === "string" && value.length <= 512, "invalid tracestate length");
  if (value === "") return value;
  const members = value.split(",");
  assert(members.length <= 32, "tracestate exceeds 32 members");
  const keys = new Set();
  const keyPattern = /^(?:[a-z][a-z0-9_*\\/-]{0,255}|[a-z0-9][a-z0-9_*\\/-]{0,240}@[a-z][a-z0-9_*\\/-]{0,13})$/;
  const valuePattern = /^[\\x20-\\x2B\\x2D-\\x3C\\x3E-\\x7E]{0,255}[\\x21-\\x2B\\x2D-\\x3C\\x3E-\\x7E]$/;
  for (const raw of members) {
    const member = raw.replace(/^[ \\t]+|[ \\t]+$/g, "");
    if (member === "") continue;
    const separator = member.indexOf("=");
    assert(separator > 0 && separator === member.lastIndexOf("="), "invalid tracestate member");
    const key = member.slice(0, separator);
    const entryValue = member.slice(separator + 1);
    assert(keyPattern.test(key), "invalid tracestate key");
    assert(!keys.has(key), "duplicate tracestate key");
    assert(entryValue.length >= 1 && entryValue.length <= 256 && valuePattern.test(entryValue), "invalid tracestate value");
    keys.add(key);
  }
  return value;
}
export function validateReceipt(receipt) {
  assert(receipt && typeof receipt === "object" && !Array.isArray(receipt), "receipt must be an object");
  for (const key of REQUIRED) assert(Object.hasOwn(receipt, key), `missing required field: ${key}`);
  for (const key of Object.keys(receipt)) assert(ALLOWED.has(key), `unknown field: ${key}`);
  assert(receipt.schema_version === 1, "unsupported schema_version");
  assert(Number.isSafeInteger(receipt.revision) && receipt.revision >= 1, "revision must be a positive safe integer");
  for (const key of ["operation_id", "tenant_id", "producer_id", "consumer_id", "destination_ref"]) assert(typeof receipt[key] === "string" && IDENTIFIER.test(receipt[key]), `invalid ${key}`);
  assert(STATES.has(receipt.status), "invalid status");
  for (const key of ["created_at", "updated_at", "expires_at"]) assert(validTimestamp(receipt[key]), `invalid ${key}`);
  assert(Date.parse(receipt.updated_at) >= Date.parse(receipt.created_at), "updated_at precedes created_at");
  assert(Number.isSafeInteger(receipt.attempt_count) && receipt.attempt_count >= 0, "invalid attempt_count");
  assert(Number.isSafeInteger(receipt.retry_count) && receipt.retry_count >= 0 && receipt.retry_count <= receipt.attempt_count, "invalid retry_count");
  if (receipt.status === "queued") assert(receipt.attempt_count === 0 && receipt.retry_count === 0, "queued receipt cannot have attempts");
  if (["attempted", "accepted", "delivered", "failed"].includes(receipt.status)) assert(receipt.attempt_count >= 1, "attempted receipt requires an attempt");
  if (receipt.status === "failed") {
    assert(receipt.failure && typeof receipt.failure === "object" && !Array.isArray(receipt.failure), "failed receipt requires failure");
    assert(Object.keys(receipt.failure).length === 2 && Object.hasOwn(receipt.failure, "category") && Object.hasOwn(receipt.failure, "code"), "failure must contain only category and code");
    assert(FAILURE_CATEGORIES.has(receipt.failure.category), "invalid failure category");
    assert(typeof receipt.failure.code === "string" && FAILURE_CODE.test(receipt.failure.code), "invalid failure code");
  } else {
    assert(!Object.hasOwn(receipt, "failure"), "failure is allowed only for failed receipts");
  }
  if (receipt.correlation_id !== undefined) assert(typeof receipt.correlation_id === "string" && IDENTIFIER.test(receipt.correlation_id), "invalid correlation_id");
  if (receipt.traceparent !== undefined) assert(typeof receipt.traceparent === "string" && TRACEPARENT.test(receipt.traceparent), "invalid traceparent");
  if (receipt.tracestate !== undefined) {
    assert(receipt.traceparent !== undefined, "tracestate requires traceparent");
    validateTracestate(receipt.tracestate);
  }
  if (receipt.tracestate !== undefined) {
    assert(receipt.traceparent !== undefined, "tracestate requires traceparent");
    validateTracestate(receipt.tracestate);
  }
  return receipt;
}

function sameJson(left, right) {
  return JSON.stringify(left) === JSON.stringify(right);
}

export function applyReceiptUpdate(current, incoming) {
  validateReceipt(current);
  validateReceipt(incoming);
  assert(current.operation_id === incoming.operation_id, "operation_id cannot change");
  for (const key of IMMUTABLE) assert(current[key] === incoming[key], `${key} is immutable`);
  if (incoming.revision < current.revision) return { outcome: "stale", receipt: current };
  if (incoming.revision === current.revision) {
    if (sameJson(current, incoming)) return { outcome: "duplicate", receipt: current };
    throw new TypeError("same revision has conflicting content");
  }
  assert(incoming.revision === current.revision + 1, "receipt revision must advance by exactly one");
  assert(Date.parse(incoming.updated_at) > Date.parse(current.updated_at), "updated_at must advance with each revision");
  assert(!TERMINAL.has(current.status), "terminal receipt cannot transition");
  const transitions = {
    queued: new Set(["attempted", "failed", "expired"]),
    attempted: new Set(["attempted", "accepted", "delivered", "failed", "expired"]),
    accepted: new Set(["delivered", "failed", "expired"])
  };
  assert(transitions[current.status]?.has(incoming.status), `illegal transition: ${current.status} -> ${incoming.status}`);
  assert(incoming.attempt_count >= current.attempt_count, "attempt_count cannot decrease");
  assert(incoming.retry_count >= current.retry_count, "retry_count cannot decrease");
  if (current.status === "queued" && incoming.status === "attempted") {
    assert(incoming.attempt_count === 1 && incoming.retry_count === 0, "first attempt must be attempt 1 with no retries");
  }
  if (current.status === "attempted" && incoming.status === "attempted") {
    assert(incoming.attempt_count === current.attempt_count + 1 && incoming.retry_count === current.retry_count + 1, "retry must increment attempt_count and retry_count");
  }
  return { outcome: "applied", receipt: incoming };
}
