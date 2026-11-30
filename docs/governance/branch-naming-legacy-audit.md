# Live branch inventory

Snapshot: 2026-11-30 UTC. Branch tips are point-in-time observations; the inventory refresh commit itself advances PR #42, so use the live PR head for any later tip.
Repository: `mojtaba-arvin/resilient-delivery`.
Default branch: `main`, tip `b6454e5215ff039b4d6464742e0b35df95de4503`.

GitHub branch search returned eight task refs plus `main`. `main` is the protected default branch. The previous administrator-visible inventory reported all task refs unprotected; protection status for task refs could not be re-read during this audit because the connected integration receives 403 from the branch-protection endpoint. Do not interpret that 403 as evidence that no organization-level rules exist.

## Open pull requests

| PR | Head branch | Head SHA | Base | Ahead / behind | Exact-head validation and disposition |
|---|---|---|---|---:|---|
| [#45](https://github.com/mojtaba-arvin/resilient-delivery/pull/45) | `fix/issue-45-github-merge-commit-subjects` | `43ec674ec8dff408059efc901c7c7378bf1f5f14` | `main` | 3 / 0 | CI #46377780665 and workflow syntax #46377754086 passed. Narrowly accepts GitHub's exact `Merge branch 'main' into <canonical-issue-branch>` subject. Genuine DCO sign-off remains outstanding. |
| [#47](https://github.com/mojtaba-arvin/resilient-delivery/pull/47) | `chore/issue-34-commit-identity-clean-sync` | `36dc03b4e4bf3cbeebf7016f6bbe0245e5399be6` | `main` | 6 / 0 | Prior head's CI #46378149760, workflow syntax #46378149764, and Commit identity #46378149893 passed. A documentation correction was added at this new head; fresh exact-head CI #46380387028, workflow syntax #46380387170, and Commit identity #46380387026 are queued / awaiting completion. Draft replacement for stale PR #35. Genuine DCO sign-off remains outstanding. |
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `88462c6b23011266194ba0ba0adaaedf20aa97d0` | `main` | 16 / 0 | Branch inventory refreshed on this head. CI #46380610660 is pending and workflow syntax #46380610845 is queued / awaiting completion. Previous head CI failed only `commit-message-validation` on GitHub's generated main-sync commit; branch-name, change-scope, and pull-request baseline passed. Revalidate after PR #45 is merged. DCO remains outstanding. |
| [#43](https://github.com/mojtaba-arvin/resilient-delivery/pull/43) | `docs/issue-24-evidence-package-refresh` | `e4d3fc67f6799f4206d72557c8b6026b2484da57` | `main` | 5 / 0 | Workflow syntax #46377228591 passed. CI #46377228597 failed `commit-message-validation` on GitHub's generated main-sync subject. Revalidate after PR #45 is merged. Documentary evidence package only; target evidence and DCO remain outstanding. |
| [#48](https://github.com/mojtaba-arvin/resilient-delivery/pull/48) | `docs/issue-44-required-check-context-audit` | `2fc586e48d88aaa1692fd8630b35d86e8bb4fcd4` | `main` | 1 / 0 | Draft documentation-only correction to remove an unverified claim about branch-protection contexts. No PR-triggered workflow run was returned at snapshot time. Does not complete Issue #44. |

## Complete branch inventory

| Branch | Tip SHA | Protection status | PR relationship / disposition |
|---|---|---|---|
| `chore/issue-34-commit-identity-clean-sync` | `36dc03b4e4bf3cbeebf7016f6bbe0245e5399be6` | Not reverified | Open Draft PR #47; clean replacement for PR #35 |
| `chore/issue-34-commit-identity-policy` | `c75d61acad97ed02aa259d53073d9161722fb75f` | Not reverified | PR #35 closed as superseded; retain historical ref |
| `fix/issue-34-commit-identity-committer-elif` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | Not reverified | Earlier isolated correction included in the old PR #35 line; retain historical ref |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | Not reverified | No PR; legacy baseline ref, preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `de653b785f035b125fcbd0fbf79e6c6a48fd6b5b` | Not reverified | Open PR #42; 19 commits ahead / 0 behind at snapshot |
| `docs/issue-24-evidence-package-refresh` | `e4d3fc67f6799f4206d72557c8b6026b2484da57` | Not reverified | Open PR #43 |
| `fix/issue-45-github-merge-commit-subjects` | `43ec674ec8dff408059efc901c7c7378bf1f5f14` | Not reverified | Open PR #45 |
| `docs/issue-44-required-check-context-audit` | `2fc586e48d88aaa1692fd8630b35d86e8bb4fcd4` | Not reverified | Open Draft PR #48 |
| `main` | `b6454e5215ff039b4d6464742e0b35df95de4503` | Protected | Default branch |

## Open issues

- #24 — target-environment production evidence. PR #43 updates the documentary package only; E-01–E-07 still require real target DNS/TLS/ingress, isolation, independent encrypted backup/restore, target-hardware benchmark, runtime security/on-call, and rollback evidence.
- #31 — zero-infrastructure workstation rehearsals. No workstation Stage 0–4 receipts are available from the current execution environment.
- #34 — transparent commit identity. PR #47 passes prior exact-head CI and dedicated identity validation; the documentation correction is awaiting fresh exact-head checks. Genuine DCO sign-off is outstanding.
- #41 — canonical issue-linked branch naming. PR #42's branch-name and baseline checks passed on its prior head; its commit-message check is blocked by the generated-sync subject regression addressed by PR #45. Latest inventory commit CI is queued.
- #44 — administrator inspection of the exact required branch-protection contexts and expected GitHub App/source remains outstanding; PR #48 corrects an unverified documentation claim but does not complete the administrator audit.

## Reconciliation notes

- PR #33 (Issue #32 title convention) merged to `main` as `b6454e5215ff039b4d6464742e0b35df95de4503`; Issue #32 is closed.
- PR #46 (commit-message policy baseline) merged as `cb3e9d410670a5ec9dc365d54c33efc272f101e2`. PR #45 is a follow-up fix for GitHub-generated main-sync subjects; its exact-head CI passes, but it is not merged yet.
- PR #35 was closed as superseded after clean replacement PR #47 passed exact-head CI, workflow syntax, and the dedicated identity workflow. PR #35's branch and the earlier helper branch were preserved; no history was rewritten or branch deleted.
- PR #38 merged as `78c871cc109d3589ed14e54fb6bafe31bb270f41` after exact-head checks. PR #33 also merged without weakening or bypassing protection.
- PR #42 and #43 each have an exact-head commit-message validation failure caused by the generated main-sync subject. The corresponding runs are failures, not passes. Re-run after PR #45 merges.
- PR #43 remains documentation-only. It does not satisfy Issue #24's target-environment evidence gates.
- PR #48 removes an unsupported assertion about the exact protected contexts; actual branch-protection contexts and their expected source remain an administrator verification task.
- The branch-name validator is PR-time enforcement, not a ref-creation hook. All observed task branch names follow the canonical issue-linked format. Existing refs are preserved; no branch has been renamed or deleted.
- The repository's contribution guidance asks contributors to sign off commits using DCO. No `Signed-off-by` trailer has been fabricated or backfilled. The repository's evidence-gated merge policy permits implementer self-review but does not permit bypassing required checks or protections.
- No paid infrastructure, external pilot, stable tag, or production-ready status is authorized by these changes.

## Safety boundary

Preserve the legacy refs and all open PR heads. Do not delete the superseded Issue #34 branches while the inventory policy requires preserving existing refs. Do not close #24 or #31 based on CI-only evidence. Do not weaken branch protection, invent contributor attestations, or claim production readiness from successful PR checks.
