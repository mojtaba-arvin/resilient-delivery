import test from "node:test";
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
import { applyReceiptUpdate, validateReceipt } from "./delivery-receipt-contract.mjs";

const base = {
  schema_version: 1,
  revision: 1,
  operation_id: "op-01",
  tenant_id: "tenant-a",
  producer_id: "checkout",
  consumer_id: "orders",
  destination_ref: "orders-primary",
  status: "queued",
  created_at: "2026-12-17T00:00:00Z",
  updated_at: "2026-12-17T00:00:00Z",
  expires_at: "2026-12-18T00:00:00Z",
  attempt_count: 0,
  retry_count: 0,
  correlation_id: "checkout-req-01",
  traceparent: "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
};
const update = (receipt, changes) => ({ ...receipt, ...changes });

test("accepts a queued receipt and the complete delivery lifecycle", () => {
  validateReceipt(base);
  const attempted = update(base, { revision: 2, status: "attempted", attempt_count: 1, updated_at: "2026-12-17T00:00:01Z" });
  const accepted = update(attempted, { revision: 3, status: "accepted", updated_at: "2026-12-17T00:00:02Z" });
  const delivered = update(accepted, { revision: 4, status: "delivered", updated_at: "2026-12-17T00:00:03Z" });
  assert.equal(applyReceiptUpdate(base, attempted).outcome, "applied");
  assert.equal(applyReceiptUpdate(attempted, accepted).outcome, "applied");
  assert.equal(applyReceiptUpdate(accepted, delivered).receipt.status, "delivered");
});

test("requires a retry to preserve operation identity and increment both counters", () => {
  const attempted = update(base, { revision: 2, status: "attempted", attempt_count: 1, updated_at: "2026-12-17T00:00:01Z" });
  const retry = update(attempted, { revision: 3, attempt_count: 2, retry_count: 1, updated_at: "2026-12-17T00:00:02Z" });
  assert.equal(applyReceiptUpdate(attempted, retry).outcome, "applied");
  assert.throws(() => applyReceiptUpdate(attempted, update(retry, { retry_count: 0 })), /retry must increment/);
});

test("requires a normalized reason for permanent failure", () => {
  const attempted = update(base, { revision: 2, status: "attempted", attempt_count: 1, updated_at: "2026-12-17T00:00:01Z" });
  const failed = update(attempted, { revision: 3, status: "failed", updated_at: "2026-12-17T00:00:02Z", failure: { category: "consumer", code: "DESTINATION_REJECTED" } });
  assert.equal(validateReceipt(failed).failure.code, "DESTINATION_REJECTED");
  assert.throws(() => validateReceipt(update(failed, { failure: { category: "consumer", code: "bad code", message: "raw exception" } })), /failure must contain only/);
});

test("supports expiry as a terminal outcome", () => {
  const expired = update(base, { revision: 2, status: "expired", updated_at: "2026-12-18T00:00:01Z" });
  assert.equal(applyReceiptUpdate(base, expired).receipt.status, "expired");
  assert.throws(() => applyReceiptUpdate(expired, update(expired, { revision: 3, status: "attempted", attempt_count: 1, updated_at: "2026-12-18T00:00:02Z" })), /terminal receipt/);
});

test("treats identical acknowledgements as duplicates and ignores stale revisions", () => {
  const attempted = update(base, { revision: 2, status: "attempted", attempt_count: 1, updated_at: "2026-12-17T00:00:01Z" });
  assert.equal(applyReceiptUpdate(attempted, attempted).outcome, "duplicate");
  assert.equal(applyReceiptUpdate(attempted, base).outcome, "stale");
  assert.throws(() => applyReceiptUpdate(attempted, update(attempted, { status: "accepted" })), /same revision has conflicting content/);
});

test("rejects unknown states, unsafe fields, malformed timestamps, and illegal transitions", () => {
  assert.throws(() => validateReceipt(update(base, { status: "processed" })), /invalid status/);
  assert.throws(() => validateReceipt(update(base, { payload: "must-not-be-captured" })), /unknown field/);
  assert.throws(() => validateReceipt(update(base, { updated_at: "not-a-date" })), /invalid updated_at/);
  assert.throws(() => applyReceiptUpdate(base, update(base, { revision: 2, status: "delivered", attempt_count: 1, updated_at: "2026-12-17T00:00:01Z" })), /illegal transition/);
});


test("validates the published receipt examples and lifecycle sequences", async () => {
  const examples = JSON.parse(await readFile(new URL("../spec/examples/delivery-receipt-v1.json", import.meta.url), "utf8"));
  assert.equal(examples.schema_version, 1);
  for (const receipt of examples.scenarios.success) validateReceipt(receipt);
  for (const receipt of examples.scenarios.retry) validateReceipt(receipt);
  validateReceipt(examples.scenarios.permanent_failure);
  validateReceipt(examples.scenarios.expiry);
  validateReceipt(examples.scenarios.duplicate_acknowledgement);
  validateReceipt(examples.scenarios.ambiguous_transport_outcome);
  for (let index = 1; index < examples.scenarios.success.length; index += 1) {
    assert.equal(applyReceiptUpdate(examples.scenarios.success[index - 1], examples.scenarios.success[index]).outcome, "applied");
  }
  for (let index = 1; index < examples.scenarios.retry.length; index += 1) {
    assert.equal(applyReceiptUpdate(examples.scenarios.retry[index - 1], examples.scenarios.retry[index]).outcome, "applied");
  }
  const duplicate = examples.scenarios.duplicate_acknowledgement;
  assert.equal(applyReceiptUpdate(duplicate, structuredClone(duplicate)).outcome, "duplicate");
  const stale = { ...duplicate, revision: 1, status: "queued", attempt_count: 0 };
  assert.equal(applyReceiptUpdate(duplicate, stale).outcome, "stale");
});


test("validates W3C tracestate syntax, bounds, and uniqueness", () => {
  const valid = update(base, { tracestate: "congo=t61rcWkgMzE,rojo=00f067aa0ba902b7,tenant@system=opaque-value" });
  assert.equal(validateReceipt(valid).tracestate, valid.tracestate);
  assert.equal(validateReceipt(update(base, { tracestate: "" })).tracestate, "");
  assert.equal(validateReceipt(update(base, { tracestate: ", congo=value , ,rojo=next" })).tracestate, ", congo=value , ,rojo=next");
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=one,vendor=two" })), /duplicate tracestate key/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "Vendor=one" })), /invalid tracestate key/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=bad,value" })), /invalid tracestate member/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=bad\tvalue" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=é" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: Array.from({ length: 33 }, (_, i) => "v" + i + "=x").join(",") })), /32 members/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "v=x".repeat(171) })), /512/);
  const withoutParent = { ...base, tracestate: "vendor=value" };
  delete withoutParent.traceparent;
  assert.throws(() => validateReceipt(withoutParent), /requires traceparent/);
});


test("validates W3C tracestate syntax, bounds, and uniqueness", () => {
  const valid = update(base, { tracestate: "congo=t61rcWkgMzE,rojo=00f067aa0ba902b7,tenant@system=opaque-value" });
  assert.equal(validateReceipt(valid).tracestate, valid.tracestate);
  assert.equal(validateReceipt(update(base, { tracestate: "" })).tracestate, "");
  assert.equal(validateReceipt(update(base, { tracestate: ", congo=value , ,rojo=next" })).tracestate, ", congo=value , ,rojo=next");
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=one,vendor=two" })), /duplicate tracestate key/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "Vendor=one" })), /invalid tracestate key/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=bad,value" })), /invalid tracestate member/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=bad\tvalue" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=é" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "vendor=" })), /invalid tracestate value/);
  assert.throws(() => validateReceipt(update(base, { tracestate: Array.from({ length: 33 }, (_, i) => "v" + i + "=x").join(",") })), /32 members/);
  assert.throws(() => validateReceipt(update(base, { tracestate: "v=x".repeat(171) })), /512/);
  const withoutParent = { ...base, tracestate: "vendor=value" }; delete withoutParent.traceparent;
  assert.throws(() => validateReceipt(withoutParent), /requires traceparent/);
});
