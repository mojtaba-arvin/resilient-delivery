#!/usr/bin/env python3
"""Validate the workstation runner's immutable base-image and tool lock."""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
DOCKERFILE = ROOT / "Dockerfile.workstation"
LOCKFILE = ROOT / "docs/workstation-runner-base-images.lock.json"
BASELINE_SCRIPT = ROOT / "scripts/workstation-baseline.mjs"


def validate(dockerfile_text: str, lock: dict[str, Any], baseline_text: str) -> None:
    if lock.get("schema_version") != 1:
        raise ValueError("unsupported base-image lock schema")
    base_images = lock.get("base_images")
    if not isinstance(base_images, list) or len(base_images) < 2:
        raise ValueError("at least two base images must be locked")

    from_refs = []
    for line in dockerfile_text.splitlines():
        match = re.match(r"^FROM\s+(\S+)", line.strip(), re.IGNORECASE)
        if match:
            from_refs.append(match.group(1))
    for image in base_images:
        reference = image.get("reference", "")
        digest = image.get("digest", "")
        if not re.fullmatch(r".+@sha256:[0-9a-f]{64}", reference):
            raise ValueError(f"base image is not digest-pinned: {reference}")
        if digest != reference.rsplit("@", 1)[1]:
            raise ValueError(f"base image digest does not match reference: {reference}")
        if reference not in from_refs:
            raise ValueError(f"locked base image is not used by Dockerfile: {reference}")

    compose = next(
        (item for item in lock.get("downloaded_tools", []) if item.get("name") == "docker-compose"),
        None,
    )
    if not compose:
        raise ValueError("Docker Compose must have a checksum lock")
    version = compose.get("version")
    if not version or f"releases/download/v{version}/docker-compose-linux-" not in dockerfile_text:
        raise ValueError("Docker Compose version does not match the locked version")
    for platform_name, artifact in compose.get("artifacts", {}).items():
        digest = artifact.get("sha256", "")
        if not re.fullmatch(r"[0-9a-f]{64}", digest) or digest not in dockerfile_text:
            raise ValueError(f"Docker Compose checksum missing from Dockerfile for {platform_name}")

    advisory_clone = dockerfile_text.find('git clone --depth 1 https://github.com/RustSec/advisory-db.git "$CARGO_HOME/advisory-db"')
    offline_mode = dockerfile_text.find("ENV CARGO_NET_OFFLINE=true")
    if advisory_clone < 0 or offline_mode < 0 or advisory_clone > offline_mode:
        raise ValueError("RustSec advisory database must be cloned before offline mode is enabled")
    if "--no-fetch" not in baseline_text:
        raise ValueError("workstation baseline must run cargo audit with --no-fetch")
    if "cargo install cargo-audit --version 0.23.0 --locked" not in dockerfile_text:
        raise ValueError("cargo-audit must be installed at the locked compatible version 0.23.0")
    if "0.23.0" not in lock.get("runtime_dependencies", {}).get("cargo_audit", ""):
        raise ValueError("cargo-audit version 0.23.0 must be recorded in the base-image lock")
    for required in (
        "ARG BUILD_RUN_ID=unknown",
        "ARG BUILD_RUN_ATTEMPT=1",
        "ARG BUILD_RUN_URL=unknown",
        "org.opencontainers.image.build.run-id",
        "org.opencontainers.image.build.run-attempt",
        "org.opencontainers.image.build.run-url",
    ):
        if required not in dockerfile_text:
            raise ValueError(f"missing immutable image build metadata declaration: {required}")


def self_test() -> None:
    lock = json.loads(LOCKFILE.read_text(encoding="utf-8"))
    dockerfile = DOCKERFILE.read_text(encoding="utf-8")
    baseline = BASELINE_SCRIPT.read_text(encoding="utf-8")
    validate(dockerfile, lock, baseline)

    for broken in (
        dockerfile.replace(lock["base_images"][0]["reference"], "docker:cli", 1),
        dockerfile.replace(lock["downloaded_tools"][0]["artifacts"]["linux/amd64"]["sha256"], "0" * 64, 1),
        dockerfile.replace("git clone --depth 1 https://github.com/RustSec/advisory-db.git", "echo skipped", 1),
    ):
        try:
            validate(broken, lock, baseline)
        except ValueError:
            continue
        raise AssertionError("invalid workstation image lock was accepted")
    try:
        validate(dockerfile, lock, baseline.replaceAll("--no-fetch", ""))
    except ValueError:
        pass
    else:
        raise AssertionError("runtime cargo audit network fetch was accepted")


def main() -> None:
    if "--self-test" in sys.argv:
        self_test()
        print("Workstation base-image lock tests passed.")
        return
    lock = json.loads(LOCKFILE.read_text(encoding="utf-8"))
    validate(DOCKERFILE.read_text(encoding="utf-8"), lock, BASELINE_SCRIPT.read_text(encoding="utf-8"))
    print("Workstation base-image lock validated.")


if __name__ == "__main__":
    main()
