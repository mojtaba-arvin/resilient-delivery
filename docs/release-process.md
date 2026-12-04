# Release Process

## Versioning

The root package and Rust collector versions must match. Releases use annotated tags named `vMAJOR.MINOR.PATCH`. The release manifest records the tag, commit, and component versions.

## Local/self-hosted release gates

A local/self-hosted release does not require a public domain, cloud account, paid host, public TLS ingress, or independent off-host backup. Before creating a stable tag or publishing a local/self-hosted release:

1. All source and exact-head CI gates pass.
2. Web SDK typecheck, tests, production build, and supported-browser checks pass.
3. Rust format, Clippy, tests, dependency audit, and release build pass.
4. Docker Compose builds and starts from a clean checkout with no paid dependency.
5. Local smoke verifies authentication, durable commit acknowledgement, idempotency, graceful restart, and SIGKILL recovery.
6. Tenant isolation regression verifies separate collector processes, volumes and credentials, cross-credential rejection, and fail-closed multi-token startup.
7. Backup/restore regression verifies checksum, clean restore, ownership, readiness, replay and conflict behavior.
8. The owner-workstation baseline, Compose smoke and three-trial benchmark receipts are attached and reviewed.
9. Documentation covers install, configuration, secrets, persistence, backup/restore, upgrades, security boundaries, troubleshooting, cleanup and rollback.

## External production profile

Public/LAN exposure is a separate operator deployment decision. It additionally requires real DNS and TLS verification, trusted ingress, independent encrypted backup/restore, target-hardware capacity trials against agreed SLO/RTO/RPO, runtime security review, on-call ownership, and a verified rollback drill. Do not claim external production readiness from local/CI evidence.

## Publish

After local/self-hosted gates pass, increment both package versions, update CHANGELOG, and create/push `vX.Y.Z`. The workflow validates tagged source and creates a **draft GitHub Release**; it does not publish publicly. The release owner reviews the local/self-hosted evidence record and scope, then may publish the draft. The workflow intentionally does not auto-increment versions or create tags.

## Stable-release boundary

A local/self-hosted stable release may be approved without a public domain or paid hosting once its local gates pass. Describe its supported scope accurately: one process/volume/credential per tenant, loopback-only default Compose binding, optional TLS/reverse-proxy profile, and OTLP protobuf/gRPC through the optional external OpenTelemetry Collector gateway. Never imply that local approval certifies a particular internet-facing deployment.

## Automated validation

Pull requests run release-manifest syntax and unit checks. Tag publication remains a separate gated workflow; a green PR check does not imply local workstation acceptance or external production approval.