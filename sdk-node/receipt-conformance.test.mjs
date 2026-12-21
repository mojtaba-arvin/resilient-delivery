import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { applyReceiptUpdate, validateReceipt } from "../scripts/delivery-receipt-contract.mjs";

const suite = JSON.parse(readFileSync(new URL("../spec/conformance/v1.2/receipt.json", import.meta.url), "utf8"));
const receipt = changes => ({ ...suite.base, ...changes });
const apply = (current, incoming) => {
  try { return applyReceiptUpdate(current, incoming).outcome; }
  catch (error) {
    if (/same revision has conflicting content/.test(error.message)) return "conflict";
    return "invalid";
  }
};

test("shared receipt conformance v" + suite.suiteVersion + " (Node.js)", () => {
  for (const vector of suite.cases) {
    const current = receipt(vector.current);
    const incoming = receipt(vector.incoming);
    assert.equal(apply(current, incoming), vector.expected, vector.id);
  }
  assert.throws(() => validateReceipt(receipt({ traceparent: suite.invalid.traceparent })), /invalid traceparent/);
  for (const flags of ["00", "01", "02", "03", "ff"]) {
    const traceparent = suite.base.traceparent.slice(0, -2) + flags;
    assert.equal(validateReceipt(receipt({ traceparent })).traceparent, traceparent);
  }
  assert.throws(() => validateReceipt(receipt({ tracestate: suite.invalid.tracestate })), /duplicate tracestate key/);
  assert.equal(validateReceipt(receipt({ tracestate: "" })).tracestate, "");
  assert.throws(() => validateReceipt({ ...suite.base, payload: "must-not-be-captured" }), /unknown field/);
  for (const vector of suite.validationCases) {
    if (vector.expected === "valid") {
      assert.doesNotThrow(() => validateReceipt(vector.receipt), vector.id);
    } else {
      assert.throws(() => validateReceipt(vector.receipt), undefined, vector.id);
    }
  }
  for (const vector of suite.compatibilityCases) {
    if (vector.expected === "valid") {
      assert.doesNotThrow(() => validateReceipt(vector.receipt), vector.id);
    } else {
      assert.throws(() => validateReceipt(vector.receipt), undefined, vector.id);
    }
  }
});
