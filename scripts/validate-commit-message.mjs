#!/usr/bin/env node
import { readFile } from "node:fs/promises";
import { validateCommitMessage } from "./commit-message-policy.mjs";

const path = process.argv[2];
if (!path) {
  console.error("Usage: node scripts/validate-commit-message.mjs <commit-message-file>");
  process.exit(2);
}
try {
  const message = await readFile(path, "utf8");
  const errors = validateCommitMessage(message);
  if (errors.length) {
    for (const error of errors) console.error(`Commit message rejected: ${error}`);
    process.exit(1);
  }
  console.log("Commit message accepted.");
} catch (error) {
  console.error(`Unable to validate commit message: ${error.message}`);
  process.exit(2);
}
