# ADR 0015: Same-tenant bearer credential overlap and revocation

- **Status:** Proposed
- **Date:** 2026-12-19
- **Related:** Issue #246, Issue #245, ADR 0013

## Context

The collector resolves a bearer credential to a stable server-configured tenant ID. A single credential per deployment makes planned token rotation require a cutover in which the old token is revoked before clients can all adopt the new token. Enabling arbitrary multiple tenant identities in one shared DuckDB deployment would violate the current fail-closed multi-tenant boundary.

## Decision

1. Permit multiple active bearer credentials only when every configured credential maps to the same stable tenant ID.
2. Keep the deployable collector restricted to exactly one distinct tenant ID per process and storage volume. Multiple distinct tenant IDs remain a startup error.
3. During rotation, configure old and new high-entropy tokens for the same tenant ID for a bounded operator-managed overlap window. Deploy the new token to clients, verify adoption, then remove the old token and restart/roll the collector to revoke it.
4. Unknown or removed tokens fail authentication. Credentials are hashed in memory for constant-time comparison; raw values are not persisted in the database or emitted in logs.
5. The overlap is explicit configuration, not a time-based expiry mechanism. Operators must complete the retirement step and record the rotation outcome in their secret-management system.

## Alternatives considered

- **Allow multiple tenant IDs in one collector:** rejected until shared-storage queue, administrative, recovery, and adversarial isolation acceptance is complete.
- **Immediate replacement with no overlap:** rejected because it creates an avoidable client cutover race.
- **Automatic token generation or secret-manager integration:** deferred; no external provider is required for the local/self-hosted product.

## Consequences

- Planned token rotation can accept old and new credentials concurrently without changing tenant identity or mixing tenant namespaces.
- Removing the old credential and restarting the service revokes it; a process restart/rollout is required for configuration changes.
- This does not implement signing-key rotation, durable security audit events, encryption-at-rest key custody, or hot credential reload. Those remain separate Issue #246 acceptance gates.
- Shared-process multi-tenant production support remains disabled.

## Verification

- Two distinct credentials configured for the same tenant authenticate to the same tenant namespace during overlap.
- Removing the old credential causes it to fail authentication while the replacement remains valid.
- Configuring credentials for multiple distinct tenant IDs is rejected by the deployable collector.
