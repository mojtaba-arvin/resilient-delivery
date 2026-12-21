import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { applyReceiptUpdate, validateReceipt } from "../../scripts/delivery-receipt-contract.mjs";

const suite = JSON.parse(readFileSync(new URL("../../spec/conformance/v1.2/receipt.json", import.meta.url), "utf8"));
const receipt = changes => ({ ...suite.base, ...changes });
const apply = (current, incoming) => {
  try { return applyReceiptUpdate(current, incoming).outcome; }
  catch (error) {
    if (/same revision has conflicting content/.test(error.message)) return "conflict";
    return "invalid";
  }
};

describe("shared receipt conformance v" + suite.suiteVersion + " (Web)", () => {
  it("applies every shared receipt revision vector and rejects unsafe metadata", () => {
    for (const vector of suite.cases) {
      expect(apply(receipt(vector.current), receipt(vector.incoming)), vector.id).toBe(vector.expected);
    }
    expect(() => validateReceipt(receipt({ traceparent: suite.invalid.traceparent }))).toThrow(/invalid traceparent/);
    for (const flags of ["00", "01", "02", "03", "ff"]) {
      const traceparent = suite.base.traceparent.slice(0, -2) + flags;
      expect(validateReceipt(receipt({ traceparent })).traceparent).toBe(traceparent);
    }
    expect(() => validateReceipt(receipt({ tracestate: suite.invalid.tracestate }))).toThrow(/duplicate tracestate key/);
    expect(validateReceipt(receipt({ tracestate: "" })).tracestate).toBe("");
    expect(() => validateReceipt({ ...suite.base, payload: "must-not-be-captured" })).toThrow(/unknown field/);
    for (const vector of suite.validationCases) {
      if (vector.expected === "valid") {
        expect(() => validateReceipt(vector.receipt), vector.id).not.toThrow();
      } else {
        expect(() => validateReceipt(vector.receipt), vector.id).toThrow();
      }
    }
    for (const vector of suite.compatibilityCases) {
      if (vector.expected === "valid") {
        expect(() => validateReceipt(vector.receipt), vector.id).not.toThrow();
      } else {
        expect(() => validateReceipt(vector.receipt), vector.id).toThrow();
      }
    }
  });
});
