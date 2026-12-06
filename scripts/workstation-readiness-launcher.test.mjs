import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmod, mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";

const launcher = fileURLToPath(new URL("./workstation-readiness.sh", import.meta.url));

async function withDockerSocket(run) {
  const root = await mkdtemp(path.join(os.tmpdir(), "workstation-launcher-"));
  const bin = path.join(root, "bin");
  await mkdir(bin);
  const socketPath = path.join(root, "docker.sock");
  const server = net.createServer();
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(socketPath, resolve);
  });
  const logPath = path.join(root, "docker.log");
  await writeFile(logPath, "");
  const writeStub = async (name, body) => {
    const file = path.join(bin, name);
    await writeFile(file, `#!/bin/sh\n${body}\n`);
    await chmod(file, 0o755);
  };
  await writeStub("uname", 'if [ "$1" = "-m" ]; then printf "%s\\n" "${WORKSTATION_TEST_ARCH:-x86_64}"; else printf "%s\\n" "${WORKSTATION_TEST_OS:-Linux}"; fi');
  await writeStub("curl", "exit 0");
  await writeStub("docker", `
printf '%s\\n' "$*" >> "$DOCKER_STUB_LOG"
if [ "$1" = "context" ] && [ "$2" = "show" ]; then
  printf '%s\\n' "\${DOCKER_STUB_CONTEXT:-desktop-linux}"
elif [ "$1" = "context" ] && [ "$2" = "inspect" ]; then
  printf '%s\\n' "$DOCKER_STUB_ENDPOINT"
elif [ "$1" = "port" ]; then
  printf '%s\\n' "127.0.0.1:49152"
fi
if [ "\${DOCKER_STUB_FAIL_HOST_NETWORK:-0}" = "1" ]; then
  case " $* " in *" --network host "*) exit 1 ;; esac
fi
exit 0
`);
  const env = {
    ...process.env,
    PATH: `${bin}:${process.env.PATH}`,
    WORKSTATION_TEST_OS: "Darwin",
    WORKSTATION_TEST_ARCH: "x86_64",
    DOCKER_STUB_ENDPOINT: `unix://${socketPath}`,
    DOCKER_STUB_CONTEXT: "desktop-linux",
    DOCKER_STUB_LOG: logPath,
    DOCKER_HOST: "",
    DOCKER_CONTEXT: "",
    GH_TOKEN: "test-token-not-a-real-secret",
    GITHUB_REPOSITORY: "mojtaba-arvin/resilient-delivery",
    WORKSTATION_RUNNER_IMAGE: "resilient-delivery-workstation:test",
    WORKSTATION_SKIP_PULL: "1",
    WORKSTATION_UPLOAD: "0",
    WORKSTATION_EXECUTION_CONTEXT: "launcher-unit-test",
    WORKSTATION_CI_PREFLIGHT: "1",
  };
  try {
    await run({ root, socketPath, logPath, env });
  } finally {
    await new Promise(resolve => server.close(resolve));
    await rm(root, { recursive: true, force: true });
  }
}

test("macOS resolves the active Docker Desktop socket and preflights host networking", async () => {
  await withDockerSocket(async ({ socketPath, logPath, env }) => {
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    const calls = await (await import("node:fs/promises")).readFile(logPath, "utf8");
    assert.match(calls, /context inspect/);
    assert.ok(calls.includes(`--volume ${socketPath}:/var/run/docker.sock`));
    assert.ok(calls.includes("--env DOCKER_HOST=unix:///var/run/docker.sock"));
    assert.match(calls, /--publish 127\.0\.0\.1::8765/);
    assert.match(calls, /--network host/);
    assert.match(calls, /--env WORKSTATION_HOST_OS=Darwin/);
    assert.match(calls, /--env WORKSTATION_HOST_ARCH=x86_64/);
    assert.match(calls, /--env WORKSTATION_CI_PREFLIGHT=1/);
  });
});

test("Apple Silicon preserves arm64 host architecture in runner evidence", async () => {
  await withDockerSocket(async ({ logPath, env }) => {
    env.WORKSTATION_TEST_ARCH = "arm64";
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    const calls = await (await import("node:fs/promises")).readFile(logPath, "utf8");
    assert.match(calls, /--env WORKSTATION_HOST_OS=Darwin/);
    assert.match(calls, /--env WORKSTATION_HOST_ARCH=arm64/);
  });
});

test("macOS fails closed when Docker Desktop host networking is unavailable", async () => {
  await withDockerSocket(async ({ env }) => {
    env.DOCKER_STUB_FAIL_HOST_NETWORK = "1";
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 2);
    assert.match(result.stderr, /Docker Desktop host networking is required/);
  });
});

test("an explicit local DOCKER_HOST is honored without inspecting a context", async () => {
  await withDockerSocket(async ({ socketPath, logPath, env }) => {
    env.WORKSTATION_TEST_OS = "Linux";
    env.DOCKER_HOST = `unix://${socketPath}`;
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    const calls = await (await import("node:fs/promises")).readFile(logPath, "utf8");
    assert.doesNotMatch(calls, /context inspect/);
    assert.match(calls, /--network host/);
  });
});

test("remote TCP Docker endpoints fail closed", async () => {
  await withDockerSocket(async ({ logPath, env }) => {
    env.DOCKER_HOST = "tcp://docker.example.test:2375";
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 2);
    assert.match(result.stderr, /local Unix-socket Docker endpoint is required/);
    const calls = await (await import("node:fs/promises")).readFile(logPath, "utf8");
    assert.doesNotMatch(calls, /docker info/);
  });
});

test("unsupported host operating systems fail closed", async () => {
  await withDockerSocket(async ({ env }) => {
    env.WORKSTATION_TEST_OS = "Windows_NT";
    const result = spawnSync("bash", [launcher], { encoding: "utf8", env });
    assert.equal(result.status, 2);
    assert.match(result.stderr, /Supported hosts are Linux and macOS/);
  });
});
