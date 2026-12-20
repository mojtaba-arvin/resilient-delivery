# Collector bearer credential rotation

This procedure rotates one tenant's collector bearer token without temporarily accepting more than one tenant identity in a collector process.

## Preconditions

- Store both token values in the deployment secret manager; do not put them in Git, command-line arguments, logs, or shell history.
- Generate a new high-entropy token of at least 32 characters.
- Keep the same stable `tenant_id` for the old and new credentials.
- Confirm the collector is still configured with exactly one distinct tenant ID and one storage volume.

## Rotation

1. Add the new `{tenant_id, token}` credential alongside the old credential in `COLLECTOR_TENANT_CREDENTIALS`.
2. Roll/restart the collector using the updated secret. Both credentials now resolve to the same tenant namespace.
3. Update clients to use the new token. Do not log either token during rollout.
4. Verify authenticated requests and tenant-scoped metrics using the new token. Confirm old clients have migrated using deployment-side inventory; collector metrics intentionally do not identify individual credential values.
5. Remove the old credential from `COLLECTOR_TENANT_CREDENTIALS` and roll/restart the collector again.
6. Verify the old token receives HTTP 401 and the new token continues to work.
7. Record rotation completion and revocation in the external secret-management/audit system.

## Failure and rollback

- If clients have not migrated, restore the overlap configuration with both credentials for the same tenant and investigate adoption before retrying.
- Never add a second tenant ID to the same collector/storage volume. The deployable service must reject that configuration.
- Do not restore a compromised token as a rollback. Generate another replacement and repeat the overlap process.
- Credential changes require a process rollout; this implementation does not hot-reload credentials or enforce an automatic overlap deadline.

## Security boundary

This procedure covers bearer-token overlap and revocation only. It does not claim signing-key rotation, immutable audit storage, KMS integration, at-rest encryption, or shared-process multi-tenant production support.
