import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";

const script = "scripts/release-manifest.mjs";
const validDigest = `sha256:${"a".repeat(64)}`;
const validRepository = "ghcr.io/mojtaba-arvin/resilient-delivery-collector";
const validCommit = "0123456789abcdef0123456789abcdef01234567";
const validProvenance = "https://github.com/mojtaba-arvin/resilient-delivery/attestations";
const packageVersion = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")).version;
const webSdkVersion = JSON.parse(readFileSync(new URL("../sdk-web/package.json", import.meta.url), "utf8")).version;
const nodeSdkVersion = JSON.parse(readFileSync(new URL("../sdk-node/package.json", import.meta.url), "utf8")).version;
const collectorVersion = readFileSync(new URL("../collector/Cargo.toml", import.meta.url), "utf8").match(/^version\\s*=\\s*"([^"]+)"/m)?.[1];
const releaseTag = `v${packageVersion}`;

function run(extra = {}) {
  return spawnSync(process.execPath, [script], {
    encoding: "utf8",
    env: { ...process.env, ...extra },
  });
}
function imageEvidence(extra = {}) {
  return {
    GITHUB_SHA: validCommit,
    RELEASE_IMAGE_REPOSITORY: validRepository,
    RELEASE_IMAGE_DIGEST: validDigest,
    RELEASE_IMAGE_PROVENANCE: validProvenance,
    ...extra,
  };
}

test("release manifest validates component version parity", () => {
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  const manifest = JSON.parse(result.stdout);
  assert.equal(manifest.version, packageVersion);
  assert.equal(manifest.components.webSdk, webSdkVersion);
  assert.equal(manifest.components.nodeSdk, nodeSdkVersion);
  assert.equal(manifest.components.collector, collectorVersion);
  assert.equal(manifest.components.collector, manifest.components.webSdk);
  assert.ok(manifest.releaseChecks.includes("backup-restore"));
  assert.ok(manifest.releaseChecks.includes("compose-smoke"));
  assert.ok(manifest.releaseChecks.includes("workstation-runner-image"));
  assert.ok(manifest.releaseChecks.includes("tenant-isolation"));
  assert.ok(manifest.operatorEvidence.includes("workstation-baseline"));
  assert.ok(manifest.operatorEvidence.includes("workstation-compose-smoke"));
  assert.ok(manifest.operatorEvidence.includes("workstation-benchmark"));
  assert.ok(manifest.operatorEvidence.includes("local-rollback"));
  assert.ok(manifest.releaseChecks.includes("schema-migration"));
  assert.ok(manifest.releaseChecks.includes("tls-ingress"));
  assert.ok(manifest.releaseChecks.includes("otlp-protobuf-grpc"));
  assert.equal(manifest.image, undefined);
});

test("tagged releases preserve actual SDK component package versions", () => {
  const result = run(imageEvidence({
    RELEASE_VERSION: packageVersion,
    GITHUB_REF_TYPE: "tag",
    GITHUB_REF_NAME: releaseTag,
  }));
  assert.equal(result.status, 0, result.stderr);
  const manifest = JSON.parse(result.stdout);
  assert.equal(manifest.version, packageVersion);
  assert.equal(manifest.tag, releaseTag);
  assert.equal(manifest.components.webSdk, webSdkVersion);
  assert.equal(manifest.components.nodeSdk, nodeSdkVersion);
  assert.equal(manifest.components.collector, collectorVersion);
  assert.equal(manifest.image.tag, releaseTag);
});

test("release manifest records immutable image digest and full source SHA", () => {
  const result = run(imageEvidence());
  assert.equal(result.status, 0, result.stderr);
  const manifest = JSON.parse(result.stdout);
  assert.deepEqual(manifest.image, {
    repository: validRepository,
    digest: validDigest,
    reference: `${validRepository}@${validDigest}`,
    tag: releaseTag,
    sourceCommit: validCommit,
    provenance: validProvenance,
  });
});

test("release manifest rejects missing or invalid image digest", () => {
  const missing = run(imageEvidence({ RELEASE_IMAGE_DIGEST: "" }));
  assert.notEqual(missing.status, 0);
  assert.match(missing.stderr, /requires repository, immutable digest, and provenance/);
  const invalid = run(imageEvidence({ RELEASE_IMAGE_DIGEST: "latest" }));
  assert.notEqual(invalid.status, 0);
  assert.match(invalid.stderr, /immutable sha256 digest/);
});

test("release manifest rejects source SHA mismatch", () => {
  const result = run(imageEvidence({ GITHUB_SHA: "not-the-tag-commit" }));
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /full 40-character source commit SHA/);
});

test("release manifest rejects mutable image references", () => {
  const result = run(imageEvidence({ RELEASE_IMAGE_REPOSITORY: "ghcr.io/mojtaba-arvin/collector:latest" }));
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /lowercase OCI repository path/);
});

test("release manifest rejects a mismatched release tag", () => {
  const result = run({ RELEASE_TAG: "v9.9.9" });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /does not match version/);
});

test("release workflow keeps prerelease tags as draft prereleases", () => {
  const workflow = readFileSync(
    new URL("../.github/workflows/release.yml", import.meta.url),
    "utf8",
  );
  assert.match(workflow, /uses:\s*softprops\/action-gh-release@8a0cd651e5b2365bd640854a3fa5dfc70e4875f3\s+# v3\.0\.4/);
  assert.doesNotMatch(workflow, /softprops\/action-gh-release@v2/);
  assert.match(workflow, /draft:\s*true/);
  assert.match(
    workflow,
    /prerelease:\s*\$\{\{\s*contains\(github\.ref_name,\s*'-'\)\s*\}\}/,
  );
});

test("release workflow passes the Buildx digest through without double-prefixing", () => {
  const workflow = readFileSync(
    new URL("../.github/workflows/release.yml", import.meta.url),
    "utf8",
  );
  assert.match(
    workflow,
    /RELEASE_IMAGE_DIGEST:\s*\$\{\{\s*steps\.image\.outputs\.digest\s*\}\}/,
  );
  assert.doesNotMatch(
    workflow,
    /RELEASE_IMAGE_DIGEST:\s*sha256:\s*\$\{\{\s*steps\.image\.outputs\.digest\s*\}\}/,
  );
});


test("release workflow emits SBOM and verifies signed provenance for the exact tag image", () => {
  const workflow = readFileSync(
    new URL("../.github/workflows/release.yml", import.meta.url),
    "utf8",
  );
  assert.match(workflow, /sbom:\s*true/);
  assert.match(workflow, /uses:\s*actions\/attest@v4/);
  assert.match(
    workflow,
    /subject-digest:\s*\$\{\{\s*steps\.image\.outputs\.digest\s*\}\}/,
  );
  assert.match(workflow, /push-to-registry:\s*true/);
  assert.match(
    workflow,
    /gh attestation verify "oci:\/\/\$IMAGE_NAME@\$IMAGE_DIGEST"/,
  );
  assert.match(workflow, /--source-digest "\$GITHUB_SHA"/);
  assert.match(workflow, /--source-ref "refs\/tags\/\$VERSION_TAG"/);
  assert.match(
    workflow,
    /--signer-workflow "\$GITHUB_REPOSITORY\/\.github\/workflows\/release\.yml"/,
  );
  assert.match(
    workflow,
    /RELEASE_IMAGE_PROVENANCE:\s*\$\{\{\s*steps\.attest\.outputs\.attestation-url\s*\}\}/,
  );
  assert.match(
    workflow,
    /subject\.get\("name"\) == image_name and subject\.get\("digest", \{\}\)\.get\("sha256"\) == expected/,
  );
});
