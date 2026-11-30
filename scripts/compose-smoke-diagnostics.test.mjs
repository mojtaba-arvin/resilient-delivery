import assert from "node:assert/strict";
import test from "node:test";
import { redactSecret } from "./compose-smoke-diagnostics.mjs";

test("redacts every occurrence of the configured bearer token", () => {
  const token = "ci-compose-smoke-token-not-a-real-secret-0123456789";
  const output = `Authorization: Bearer ${token}\nretry token=${token}`;
  assert.equal(
    redactSecret(output, token),
    "Authorization: Bearer [REDACTED]\nretry token=[REDACTED]",
  );
});

test("preserves ordinary output and handles empty values", () => {
  assert.equal(redactSecret("container exited with code 1", "secret"), "container exited with code 1");
  assert.equal(redactSecret(null, "secret"), "");
  assert.equal(redactSecret("some output", ""), "some output");
});
