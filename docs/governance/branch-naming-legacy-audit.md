# Legacy branch inventory

Snapshot: 2026-11-30 UTC, after PR #38 merged. Repository: `mojtaba-arvin/resilient-delivery`.
Default branch at snapshot: `main`, tip `78c871cc109d3589ed14e54fb6bafe31bb270f41`.
GitHub returned eight refs. `main` is protected; the seven task refs are unprotected. This snapshot was taken before the audit commit below; the audit commit itself advances `chore/issue-41-enforce-branch-naming-rollout` from `39029ace01098a44161d41b3739cdccf8ee2feea`.

## Open pull requests

| PR | Head branch | Head SHA at snapshot | Base | Disposition |
|---|---|---|---|---|
| [#33](https://github.com/mojtaba-arvin/resilient-delivery/pull/33) | `docs/issue-32-issue-title-contract` | `dc56b483db5f2819829334f13d57c6bc93d90dd0` | `main` | Issue-title contract; current-main synchronized; exact-head CI pending |
| [#35](https://github.com/mojtaba-arvin/resilient-delivery/pull/35) | `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | `main` | Commit identity implementation; validator correction prepared on separate fix branch; DCO remains |
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `39029ace01098a44161d41b3739cdccf8ee2feea` | `docs/issue-32-issue-title-contract` | Stacked on PR #33; preserve dependency; DCO remains before merge |
| [#43](https://github.com/mojtaba-arvin/resilient-delivery/pull/43) | `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | `main` | Evidence package; synchronized with current main; exact-head CI pending; genuine DCO sign-off remains |

## Complete branch inventory

| Branch | Current tip SHA at snapshot | Protected | PR relationship / disposition |
|---|---|---:|---|
| `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | No | Open PR #35; preserve |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | No | No PR; legacy baseline ref, preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `39029ace01098a44161d41b3739cdccf8ee2feea` | No | Open PR #42; stacked on #33; this audit commit advances it |
| `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | No | Open PR #43; preserve |
| `docs/issue-24-target-evidence-package` | `0270d992026daa1e920359f09849fd0eae9e94e3` | No | Closed/superseded PR #36; stale branch, no longer needed for active work |
| `docs/issue-32-issue-title-contract` | `dc56b483db5f2819829334f13d57c6bc93d90dd0` | No | Open PR #33; preserve |
| `fix/issue-34-commit-identity-committer-elif` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | No | Isolated corrective commit for PR #35; no PR yet; preserve |
| `main` | `78c871cc109d3589ed14e54fb6bafe31bb270f41` | Yes | Protected default branch; only naming exception |

## Reconciliation notes

- PR #46 (Issue #45 commit-message policy) merged to `main` as `cb3e9d410670a5ec9dc365d54c33efc272f101e2`; its task branch was automatically deleted.
- PR #38 (Issue #37 evidence-gated merge) merged as `78c871cc109d3589ed14e54fb6bafe31bb270f41`; its branch was automatically deleted and Issue #37 closed.
- PR #36 is closed and superseded by PR #43; its branch remains because closing a PR does not delete the ref.
- PR #42's branch was not renamed or deleted. Its stacked base remains PR #33 until #33 merges; afterward retarget to `main`, refresh this inventory, and verify the resulting merge base and diff.
- PR #33, #38, #42, and #43 synchronization used two-parent merge commits with current `main` as first parent and the prior branch head as second parent; no existing commit was rewritten or force-pushed.
- The branch-name validator is PR-time enforcement, not a ref-creation hook. No bot-generated refs were found.
