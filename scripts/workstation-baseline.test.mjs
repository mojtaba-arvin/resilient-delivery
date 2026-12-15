import test from "node:test";
import assert from "node:assert/strict";
import { collectorComposeBuildEnvironment } from "./workstation-baseline.mjs";

test("dashboard build supplies a non-secret Compose interpolation token", () => {
  assert.deepEqual(collectorComposeBuildEnvironment(), {
    COLLECTOR_BEARER_TOKEN: "workstation-build-placeholder",
  });
});
