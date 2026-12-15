#!/usr/bin/env python3
"""Create a checksummed, source- and image-bound workstation evidence manifest."""
from __future__ import annotations

import argparse
import hashlib
import json
import platform
import re
import subprocess
import tempfile
from datetime import datetime
from pathlib import Path
from typing import Any

STAGES = {
    "stage-0": "scripts/workstation-baseline.mjs --run",
    "stage-1": "scripts/compose-smoke.mjs",
    "stage-3": "scripts/benchmark-collector.mjs --requests=100 --concurrency=8 --warmup=20 --trials=3 --pause-ms=5000",
}


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def command_output(*command: str) -> str | None:
    try:
        result = subprocess.run(
            command, check=True, capture_output=True, text=True, timeout=15
        )
        return result.stdout.strip() or None
    except (OSError, subprocess.SubprocessError):
        return None


def parse_time(value: str, field: str) -> datetime:
    try:
        parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as exc:
        raise ValueError(f"{field} must be an ISO-8601 timestamp") from exc
    if parsed.tzinfo is None:
        raise ValueError(f"{field} must include a timezone")
    return parsed


def build_manifest(args: argparse.Namespace) -> dict[str, Any]:
    if not re.fullmatch(r"[0-9a-f]{40}", args.source_sha):
        raise ValueError("source SHA must be a full lowercase 40-character commit")
    if not re.fullmatch(
        r"ghcr\.io/mojtaba-arvin/resilient-delivery-workstation@sha256:[0-9a-f]{64}",
        args.image_ref,
    ):
        raise ValueError("runner image must be pinned to the exact GHCR sha256 digest")
    if not re.fullmatch(r"[0-9]+", args.build_run_id):
        raise ValueError("build run ID must be numeric")
    if not re.fullmatch(r"[1-9][0-9]*", args.build_run_attempt):
        raise ValueError("build run attempt must be a positive integer")
    expected_build_url = (
        "https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/"
        + args.build_run_id
    )
    if args.build_run_url != expected_build_url:
        raise ValueError("build run URL must match the image's build run ID")
    if not args.run_id.strip():
        raise ValueError("execution run ID must not be empty")
    if args.status not in {"passed", "failed"}:
        raise ValueError("status must be passed or failed")
    if args.execution_mode not in {"bounded-preflight", "workstation-acceptance", "hosted-final-image-runtime-ci"}:
        raise ValueError("unsupported execution mode")
    if args.exit_code < 0:
        raise ValueError("exit code must be non-negative")
    if args.status == "passed" and args.exit_code != 0:
        raise ValueError("passed evidence must have exit code 0")
    if args.status == "failed" and args.exit_code == 0:
        raise ValueError("failed evidence must have a non-zero exit code")
    if args.failed_stage and args.failed_stage not in {*STAGES, "preflight"}:
        raise ValueError("failed stage is not a declared stage")

    started = parse_time(args.started_at, "started_at")
    ended = parse_time(args.ended_at, "ended_at")
    if ended < started:
        raise ValueError("ended_at must not precede started_at")

    evidence_dir = Path(args.evidence_dir).resolve()
    if not evidence_dir.is_dir():
        raise ValueError("evidence directory must exist")

    completed = [
        stage for stage in STAGES
        if (evidence_dir / f"{stage}.completed").is_file()
    ]
    if args.execution_mode in {"workstation-acceptance", "hosted-final-image-runtime-ci"} and args.status == "passed":
        if completed != list(STAGES):
            raise ValueError("successful workstation acceptance requires Stage 0, 1, and 3 receipts")

    payloads = []
    for path in sorted(evidence_dir.rglob("*")):
        if not path.is_file() or path.name in {"manifest.json", "checksums.sha256"}:
            continue
        payloads.append({
            "path": path.relative_to(evidence_dir).as_posix(),
            "size_bytes": path.stat().st_size,
            "sha256": sha256_file(path),
        })

    image_digest = args.image_ref.rsplit("@", 1)[1]
    manifest = {
        "schema_version": 1,
        "status": args.status,
        "source": {
            "repository": "mojtaba-arvin/resilient-delivery",
            "commit": args.source_sha,
            "commit_url": f"https://github.com/mojtaba-arvin/resilient-delivery/commit/{args.source_sha}",
        },
        "runner_image": {
            "reference": args.image_ref,
            "digest": image_digest,
            "source_commit": args.source_sha,
            "build_run_id": args.build_run_id,
            "build_run_attempt": int(args.build_run_attempt),
            "build_run_url": args.build_run_url,
        },
        "execution": {
            "mode": args.execution_mode,
            "run_id": args.run_id,
            "started_at": started.isoformat().replace("+00:00", "Z"),
            "ended_at": ended.isoformat().replace("+00:00", "Z"),
            "exit_code": args.exit_code,
            "failed_stage": args.failed_stage or None,
            "completed_stages": completed,
            "stage_commands": STAGES if args.execution_mode in {"workstation-acceptance", "hosted-final-image-runtime-ci"} else {},
            "not_run_stages": (
                [stage for stage in STAGES if stage not in completed]
                if args.execution_mode in {"workstation-acceptance", "hosted-final-image-runtime-ci"} else list(STAGES)
            ),
            "execution_context": args.execution_context,
        },
        "security_databases": {
            "rustsec_advisory_db_commit": command_output(
                "git", "-C", "/usr/local/cargo/advisory-db", "rev-parse", "HEAD"
            ),
        },
        "host": {
            "os": platform.system(),
            "platform": platform.platform(),
            "kernel": platform.release(),
            "architecture": platform.machine(),
            "docker_client_version": command_output(
                "docker", "version", "--format", "{{.Client.Version}}"
            ),
            "docker_server_version": command_output(
                "docker", "version", "--format", "{{.Server.Version}}"
            ),
            "docker_compose_version": command_output("docker", "compose", "version", "--short"),
        },
        "payloads": payloads,
        "limitations": [
            "Linux workstation runner only; this receipt is not macOS acceptance.",
            "Engineering acceptance evidence is not a production SLO or capacity guarantee.",
            "Stage 2 tenant isolation and backup/restore evidence is reviewed from exact-head CI separately.",
            "GitHub-hosted final-image runtime evidence is not owner-workstation acceptance.",
            "No external production deployment, provider spend, or production domain is authorized by this receipt.",
        ],
    }
    if args.status == "failed" and not args.failed_stage:
        manifest["execution"]["failed_stage"] = "unknown"
    return manifest


def write_manifest(args: argparse.Namespace) -> dict[str, Any]:
    evidence_dir = Path(args.evidence_dir).resolve()
    manifest = build_manifest(args)
    manifest_path = evidence_dir / "manifest.json"
    manifest_path.write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )

    checksum_paths = [
        path for path in sorted(evidence_dir.rglob("*"))
        if path.is_file() and path.name != "checksums.sha256"
    ]
    lines = [
        f"{sha256_file(path)}  {path.relative_to(evidence_dir).as_posix()}"
        for path in checksum_paths
    ]
    (evidence_dir / "checksums.sha256").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return manifest


def self_test() -> None:
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        (root / "README.txt").write_text("sanitized receipt\n", encoding="utf-8")
        (root / "stage-0.completed").write_text("ok\n", encoding="utf-8")
        (root / "stage-1.completed").write_text("ok\n", encoding="utf-8")
        (root / "stage-3.completed").write_text("ok\n", encoding="utf-8")
        args = argparse.Namespace(
            evidence_dir=str(root),
            source_sha="a" * 40,
            image_ref="ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:" + "b" * 64,
            build_run_id="12345678",
            build_run_attempt="2",
            build_run_url="https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/12345678",
            run_id="owner-run-001",
            started_at="2026-12-12T08:00:00Z",
            ended_at="2026-12-12T08:10:00Z",
            status="passed",
            exit_code=0,
            failed_stage="",
            execution_mode="workstation-acceptance",
            execution_context="self-test",
        )
        manifest = write_manifest(args)
        assert manifest["execution"]["completed_stages"] == list(STAGES)
        args.execution_mode = "hosted-final-image-runtime-ci"
        hosted_manifest = build_manifest(args)
        assert hosted_manifest["execution"]["mode"] == "hosted-final-image-runtime-ci"
        (root / "stage-3.completed").unlink()
        try:
            build_manifest(args)
        except ValueError:
            pass
        else:
            raise AssertionError("hosted final-image pass without all required stages was accepted")
        (root / "stage-3.completed").write_text("ok\\n", encoding="utf-8")
        args.execution_mode = "workstation-acceptance"
        assert (root / "manifest.json").is_file()
        checksums = (root / "checksums.sha256").read_text(encoding="utf-8")
        assert "manifest.json" in checksums and "README.txt" in checksums

        args.image_ref = "ghcr.io/mojtaba-arvin/resilient-delivery-workstation:latest"
        try:
            build_manifest(args)
        except ValueError:
            pass
        else:
            raise AssertionError("mutable image tag was accepted")

        args.image_ref = "ghcr.io/mojtaba-arvin/resilient-delivery-workstation@sha256:" + "b" * 64
        args.status = "passed"
        args.exit_code = 1
        try:
            build_manifest(args)
        except ValueError:
            pass
        else:
            raise AssertionError("passed evidence with non-zero exit code was accepted")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir")
    parser.add_argument("--source-sha")
    parser.add_argument("--image-ref")
    parser.add_argument("--build-run-id")
    parser.add_argument("--build-run-attempt")
    parser.add_argument("--build-run-url")
    parser.add_argument("--run-id")
    parser.add_argument("--started-at")
    parser.add_argument("--ended-at")
    parser.add_argument("--status", choices=("passed", "failed"))
    parser.add_argument("--exit-code", type=int)
    parser.add_argument("--failed-stage", default="")
    parser.add_argument("--execution-mode", choices=("bounded-preflight", "workstation-acceptance", "hosted-final-image-runtime-ci"))
    parser.add_argument("--execution-context", default="owner Linux workstation")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
        print("Workstation evidence manifest tests passed.")
        return
    required = (
        "evidence_dir", "source_sha", "image_ref", "build_run_id", "build_run_attempt", "build_run_url",
        "run_id", "started_at", "ended_at", "status", "exit_code", "execution_mode",
    )
    missing = [field for field in required if getattr(args, field) is None]
    if missing:
        parser.error("missing required arguments: " + ", ".join(missing))
    write_manifest(args)


if __name__ == "__main__":
    main()
