import { readFileSync } from "node:fs";

const root = new URL("../", import.meta.url);
const packageJson = JSON.parse(readFileSync(new URL("package.json", root), "utf8"));
const webSdkPackage = JSON.parse(readFileSync(new URL("sdk-web/package.json", root), "utf8"));
const nodeSdkPackage = JSON.parse(readFileSync(new URL("sdk-node/package.json", root), "utf8"));
const cargoToml = readFileSync(new URL("collector/Cargo.toml", root), "utf8");
const cargoVersion = cargoToml.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const version = process.env.RELEASE_VERSION ?? packageJson.version;
const commit = process.env.GITHUB_SHA ?? "local";
const refName = process.env.GITHUB_REF_TYPE === "tag" ? process.env.GITHUB_REF_NAME : undefined;
const tag = process.env.RELEASE_TAG ?? (refName?.startsWith("v") ? refName : "v" + version);
if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error("Release version must be valid SemVer");
if (packageJson.version !== cargoVersion) throw new Error("Version mismatch: package.json=" + packageJson.version + ", Cargo.toml=" + cargoVersion);
if (webSdkPackage.version !== packageJson.version) throw new Error("Version mismatch: sdk-web/package.json=" + webSdkPackage.version + ", package.json=" + packageJson.version);
if (nodeSdkPackage.version !== packageJson.version) throw new Error("Version mismatch: sdk-node/package.json=" + nodeSdkPackage.version + ", package.json=" + packageJson.version);
if (tag !== "v" + version) throw new Error("Tag " + tag + " does not match version v" + version);

const imageRepository = process.env.RELEASE_IMAGE_REPOSITORY;
const imageDigest = process.env.RELEASE_IMAGE_DIGEST;
const provenance = process.env.RELEASE_IMAGE_PROVENANCE;
const imageValues = [imageRepository, imageDigest, provenance];
const hasImageEvidence = imageValues.some((value) => value !== undefined && value !== "");
if (hasImageEvidence && imageValues.some((value) => !value)) {
  throw new Error("Image evidence requires repository, immutable digest, and provenance");
}
if (hasImageEvidence) {
  if (!/^[a-z0-9]+(?:[._/-][a-z0-9]+)*$/.test(imageRepository)) {
    throw new Error("Release image repository must be a lowercase OCI repository path");
  }
  if (!/^sha256:[a-f0-9]{64}$/.test(imageDigest)) {
    throw new Error("Release image digest must be an immutable sha256 digest");
  }
  if (!/^https:\/\//.test(provenance)) {
    throw new Error("Release image provenance must be an HTTPS URL");
  }
  if (!/^[a-f0-9]{40}$/.test(commit)) {
    throw new Error("Image release manifest requires the full 40-character source commit SHA");
  }
}

const manifest = {
  name: "resilient-delivery",
  version,
  tag,
  commit,
  components: {
    webSdk: webSdkPackage.version,
    nodeSdk: nodeSdkPackage.version,
    collector: cargoVersion,
    otlpGateway: "opentelemetry-collector-contrib:0.120.0",
  },
  ...(hasImageEvidence ? {
    image: {
      repository: imageRepository,
      digest: imageDigest,
      reference: imageRepository + "@" + imageDigest,
      tag,
      sourceCommit: commit,
      provenance,
    },
  } : {}),
  releaseChecks: [
    "web-sdk", "browser-matrix", "collector", "schema-migration",
    "security-audit", "network-resilience", "otlp-gateway",
    "otlp-protobuf-grpc", "tls-ingress", "container-image",
    "compose-smoke", "workstation-runner-image", "tenant-isolation",
    "physical-compaction", "backup-restore",
  ],
  operatorEvidence: [
    "workstation-baseline",
    "workstation-compose-smoke",
    "workstation-benchmark",
    "local-rollback",
  ],
};
process.stdout.write(JSON.stringify(manifest, null, 2) + "\n");
