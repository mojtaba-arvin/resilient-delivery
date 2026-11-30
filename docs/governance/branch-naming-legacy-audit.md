# Legacy branch inventory

Snapshot: 2026-11-30 UTC. Repository: `mojtaba-arvin/resilient-delivery`.
Default branch: `main`. Default-branch tip at audit time: `cb3e9d410670a5ec9dc365d54c33efc272f101e2`.

GitHub's branches endpoint returned nine refs. GitHub reports `main` protected and all eight task refs unprotected. This is a point-in-time inventory; re-query refs and PR relationships before any later cleanup.

## Open pull requests

| PR | Head branch | Head SHA | Base | Disposition |
|---|---|---|---|---|
| [#33](https://github.com/mojtaba-arvin/resilient-delivery/pull/33) | `docs/issue-32-issue-title-contract` | `ce9be112adc5c2a3b2956b39910bbab26c894713` | `main` | Issue-title contract; current-main merge commit added without rewriting history; exact-head CI pending |
| [#35](https://github.com/mojtaba-arvin/resilient-delivery/pull/35) | `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | `main` | Commit identity implementation; validator fixture failure and DCO/sign-off handling remain |
| [#38](https://github.com/mojtaba-arvin/resilient-delivery/pull/38) | `docs/issue-37-evidence-gated-merge` | `8818831b024336c53843195d0e6bdedd62f26a74` | `main` | Evidence-gated merge playbook; current-main merge commit added without rewriting history; exact-head CI pending |
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `39781374f04bd5f1d766a837dfb9136235664a25` | `docs/issue-32-issue-title-contract` | Stacked on PR #33; current-main merge commit and refreshed inventory added without rewriting history; retarget only after #33 merges |
| [#43](https://github.com/mojtaba-arvin/resilient-delivery/pull/43) | `docs/issue-24-evidence-package-refresh` | `c93f5fcb233d7afbc470a03ed305c43dfc4f0e91` | `main` | Target evidence package; checks passed on prior head; merge intentionally held for genuine DCO sign-off |

## Complete branch inventory

| Branch | Current tip SHA | Protected | PR relationship / disposition |
|---|---|---:|---|
| `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | No | Open PR #35; preserve |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | No | No PR; legacy baseline ref, preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `39781374f04bd5f1d766a837dfb9136235664a25` | No | Open PR #42, stacked on #33; preserve |
| `docs/issue-24-evidence-package-refresh` | `c93f5fcb233d7afbc470a03ed305c43dfc4f0e91` | No | Open PR #43; preserve |
| `docs/issue-24-target-evidence-package` | `0270d992026daa1e920359f09849fd0eae9e94e3` | No | Closed/superseded PR #36; stale branch, no longer needed for active work |
| `docs/issue-32-issue-title-contract` | `ce9be112adc5c2a3b2956b39910bbab26c894713` | No | Open PR #33; preserve |
| `docs/issue-37-evidence-gated-merge` | `8818831b024336c53843195d0e6bdedd62f26a74` | No | Open PR #38; preserve |
| `fix/issue-34-commit-identity-committer-elif` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | No | Corrective branch for PR #35; currently identical to PR head, preserve |
| `main` | `cb3e9d410670a5ec9dc365d54c33efc272f101e2` | Yes | Protected default branch; only naming exception |

## Reconciliation notes

- PR #46 (Issue #45 commit-message policy) merged to `main` as `cb3e9d410670a5ec9dc365d54c33efc272f101e2`; its task branch was automatically deleted.
- PR #36 was closed as superseded by PR #43; its branch remains because closing a PR does not delete the ref.
- PR #42's branch was not renamed or deleted. Its stacked base remains PR #33 until #33 merges; afterward retarget to `main` and verify the resulting diff and merge base.
- No existing branch was force-updated, renamed, or deleted. PR #33, #38, and #42 were advanced by two-parent merge commits with current `main` as first parent and their prior heads as second parents.
- The branch-name validator is PR-time enforcement, not a ref-creation hook. No bot-generated refs were found in this inventory.
