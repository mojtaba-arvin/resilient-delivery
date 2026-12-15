#!/usr/bin/env node
import { execFile as execFileCallback } from "node:child_process";
import { promisify } from "node:util";
import { writeFile } from "node:fs/promises";
import os from "node:os";
import { pathToFileURL } from "node:url";

const execFile = promisify(execFileCallback);
const options = parseArgs(process.argv.slice(2));
const runChecks = options.runChecks;
const outputPath = options.outputPath;
const image = "resilient-delivery-collector:local";

export function summarizeCommand(command, result) {
  return {
    command,
    exit_code: result.code ?? 0,
    duration_ms: result.duration_ms ?? 0,
    ...(result.stdout ? { output: result.stdout.trim().slice(0, 500) } : {}),
  };
}

export function collectorArtifactInstallCommands(targetDir = process.env.CARGO_TARGET_DIR || "target", artifactsDir = "/tmp/resilient-delivery-collector-context") {
  const binaries = [
    ["resilient-delivery-collector", "resilient-delivery-collector"],
    ["compact", "compact"],
    ["export_parquet", "export-parquet"],
  ].map(([source, destination]) => [
    `stage collector runtime binary ${source}`,
    "install",
    ["-D", "-m", "0755", `${targetDir}/release/${source}`, `${artifactsDir}/${destination}`],
  ]);
  return [
    ...binaries,
    ["stage prebuilt collector Dockerfile", "install", ["-D", "-m", "0644", "Dockerfile.collector-prebuilt", `${artifactsDir}/Dockerfile`]],
  ];
}

export function collectorImageBuildArgs(image, artifactsDir = "/tmp/resilient-delivery-collector-context") {
  return ["build", "--tag", image, artifactsDir];
}

export function collectorComposeBuildEnvironment() {
  // Compose interpolates every service, including optional profiles, before it
  // selects the requested build target. The OTLP profile requires this value;
  // a non-secret placeholder is sufficient because this command only builds.
  return { COLLECTOR_BEARER_TOKEN: "workstation-build-placeholder" };
}

export function collectorBaselineCommands() {
  return [
    ["pnpm typecheck", "pnpm", ["typecheck"]],
    ["pnpm test", "pnpm", ["test"]],
    ["pnpm build", "pnpm", ["build"]],
    ["cargo audit --no-fetch --file collector/Cargo.lock --deny warnings --ignore RUSTSEC-2026-0543", "cargo", ["audit", "--no-fetch", "--file", "collector/Cargo.lock", "--deny", "warnings", "--ignore", "RUSTSEC-2026-0543"]],
    ["cargo fmt --manifest-path collector/Cargo.toml -- --check", "cargo", ["fmt", "--manifest-path", "collector/Cargo.toml", "--", "--check"]],
    ["cargo clippy --locked --manifest-path collector/Cargo.toml --all-targets -- -D warnings", "cargo", ["clippy", "--locked", "--manifest-path", "collector/Cargo.toml", "--all-targets", "--", "-D", "warnings"]],
    ["cargo test --locked --manifest-path collector/Cargo.toml -- --test-threads=1", "cargo", ["test", "--locked", "--manifest-path", "collector/Cargo.toml", "--", "--test-threads=1"]],
    ["cargo build --locked --release --manifest-path collector/Cargo.toml", "cargo", ["build", "--locked", "--release", "--manifest-path", "collector/Cargo.toml"]],
    ...collectorArtifactInstallCommands(),
    [`docker build -t ${image} /tmp/resilient-delivery-collector-context`, "docker", collectorImageBuildArgs(image)],
    ["docker compose build dashboard", "docker", ["compose", "build", "dashboard"], collectorComposeBuildEnvironment()],
  ];
}

export function parseArgs(values) {
  const output = values.find(value => value.startsWith("--output="));
  return { runChecks: values.includes("--run"), outputPath: output?.slice(9) || "workstation-baseline.json" };
}

export function isCleanWorktree(result) {
  return result.code === 0 && (result.stdout ?? "").trim() === "";
}

async function execute(command, argv = [], { capture = true, env = process.env } = {}) {
  const started = Date.now();
  try {
    const result = await execFile(command, argv, { timeout: 30 * 60 * 1000, maxBuffer: 8 * 1024 * 1024, env: { ...process.env, ...env } });
    if (!capture) {
      process.stdout.write(result.stdout);
      process.stderr.write(result.stderr);
    }
    return { code: 0, stdout: result.stdout ?? "", duration_ms: Date.now() - started };
  } catch (error) {
    if (!capture) {
      if (error.stdout) process.stdout.write(error.stdout);
      if (error.stderr) process.stderr.write(error.stderr);
      process.stderr.write(`Command failed: ${command} ${argv.join(" ")} (exit ${error.code ?? "unknown"})\\n`);
    }
    return { code: typeof error.code === "number" ? error.code : 1, stdout: "", duration_ms: Date.now() - started };
  }
}

async function version(command, argv) {
  const result = await execute(command, argv);
  return summarizeCommand(`${command} ${argv.join(" ")}`, result);
}

async function main() {
  const imageSnapshot = Boolean(process.env.WORKSTATION_SOURCE_COMMIT);
  const sourceResult = imageSnapshot ? null : await execute("git", ["rev-parse", "HEAD"]);
  const worktreeResult = imageSnapshot ? null : await execute("git", ["status", "--porcelain"]);
  const metadata = {
    captured_at: new Date().toISOString(),
    source_commit: process.env.WORKSTATION_SOURCE_COMMIT ?? (sourceResult?.code === 0 ? sourceResult.stdout.trim() : "unavailable"),
    worktree: {
      status: imageSnapshot ? "image-snapshot" : (worktreeResult?.stdout ?? "").trim(),
      status_exit_code: imageSnapshot ? 0 : (worktreeResult?.code ?? 1),
    },
    host: { platform: os.platform(), release: os.release(), architecture: os.arch(), cpu_count: os.cpus().length, total_memory_bytes: os.totalmem() },
    tools: {},
    checks: [],
    container: { image, image_id: null },
    mode: runChecks ? "full-baseline" : "metadata-only",
  };
  for (const [name, command, argv] of [
    ["node", "node", ["--version"]], ["pnpm", "pnpm", ["--version"]],
    ["rustc", "rustc", ["--version"]], ["cargo", "cargo", ["--version"]],
    ["docker", "docker", ["version", "--format", "{{.Client.Version}} / {{.Server.Version}}"]],
    ["docker_compose", "docker", ["compose", "version", "--short"]],
  ]) metadata.tools[name] = await version(command, argv);

  if (runChecks) {
    for (const [label, command, argv, env] of collectorBaselineCommands()) {
      process.stderr.write(`\\n==> ${label}\\n`);
      const result = await execute(command, argv, { capture: false, ...(env ? { env } : {}) });
      metadata.checks.push(summarizeCommand(label, result));
    }
    const inspect = await execute("docker", ["image", "inspect", image, "--format", "{{.Id}}"]);
    metadata.container.image_id = inspect.code === 0 ? inspect.stdout.trim() : null;
    metadata.container.inspect_exit_code = inspect.code;
  }

  metadata.worktree.clean = imageSnapshot || isCleanWorktree(worktreeResult ?? { code: 1, stdout: "" });
  metadata.success = metadata.source_commit !== "unavailable"
    && metadata.worktree.clean
    && Object.values(metadata.tools).every(tool => tool.exit_code === 0)
    && (!runChecks || metadata.checks.every(check => check.exit_code === 0) && Boolean(metadata.container.image_id));
  await writeFile(outputPath, JSON.stringify(metadata, null, 2) + "\\n", { mode: 0o600 });
  process.stdout.write(JSON.stringify({ output: outputPath, source_commit: metadata.source_commit, clean_worktree: metadata.worktree.clean, mode: metadata.mode, success: metadata.success, checks: metadata.checks.length, image_id: metadata.container.image_id }, null, 2) + "\\n");
  if (!metadata.success) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch(error => { process.stderr.write(`${error.message}\\n`); process.exitCode = 1; });
}
