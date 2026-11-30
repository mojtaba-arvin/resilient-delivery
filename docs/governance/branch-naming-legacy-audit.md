# Legacy branch inventory

Snapshot: 2026-11-30 UTC. Repository: `mojtaba-arvin/resilient-delivery`.
Default branch: `main`, tip `78c871cc109d3589ed14e54fb6bafe31bb270f41`.
GitHub returned seven refs. `main` is protected; the six task refs are unprotected. This snapshot records branch tips before the inventory commit below; that commit will advance the PR #42 branch from `66ee45616fba0b5df8036bc41bfd42c724f2175e`.

## Open pull requests

| PR | Head branch | Head SHA at snapshot | Base | Disposition |
|---|---|---|---|---|
| [#33](https://github.com/mojtaba-arvin/resilient-delivery/pull/33) | `docs/issue-32-issue-title-contract` | `dc56b483db5f2819829334f13d57c6bc93d90dd0` | `main` | Issue-title contract; exact-head CI pending |
| [#35](https://github.com/mojtaba-arvin/resilient-delivery/pull/35) | `chore/issue-34-commit-identity-policy` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | `main` | Validator correction included; exact-head CI pending; genuine DCO sign-off remains |
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `66ee45616fba0b5df8036bc41bfd42c724f2175e` | `docs/issue-32-issue-title-contract` | Stacked on #33; synchronized with exact #33 head and reported clean; exact-head CI pending |
| [#43](https://github.com/mojtaba-arvin/resilient-delivery/pull/43) | `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | `main` | Evidence package; docs-only exact-head CI pending; genuine DCO sign-off remains |

## Complete branch inventory

| Branch | Current tip SHA at snapshot | Protected | PR relationship / disposition |
|---|---|---:|---|
| `chore/issue-34-commit-identity-policy` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | No | Open PR #35; contains validator fix |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | No | No PR; legacy baseline ref, preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `66ee45616fba0b5df8036bc41bfd42c724f2175e` | No | Open PR #42; stacked on #33; exact #33 head merged into this branch with a two-parent commit; this audit commit advances it |
| `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | No | Open PR #43; preserve |
| `docs/issue-32-issue-title-contract` | `dc56b483db5f2819829334f13d57c6bc93d90dd0` | No | Open PR #33; preserve |
| `fix/issue-34-commit-identity-committer-elif` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | No | Redundant pointer to the exact commit now included in PR #35; no independent work remains on this ref |
| `main` | `78c871cc109d3589ed14e54fb6bafe31bb270f41` | Yes | Protected default branch; only naming exception |

## Reconciliation notes

- PR #46 (Issue #45 commit-message policy) merged to `main` as `cb3e9d410670a5ec9dc365d54c33efc272f101e2`; its task branch was automatically deleted.
- PR #38 (Issue #37 evidence-gated merge) merged as `78c871cc109d3589ed14e54fb6bafe31bb270f41`; its branch was automatically deleted and Issue #37 closed.
- PR #36 was closed as superseded by PR #43. Its old branch is no longer present in the current GitHub branch listing.
- PR #42's branch was reconciled with exact PR #33 head `dc56b483db5f2819829334f13d57c6bc93d90dd0` using merge commit `66ee45616fba0b5df8036bc41bfd42c724f2175e`; first parent is the prior #42 head and second parent is #33. The add/add conflict in `AGENTS.md` was resolved by preserving the complete Issue-title policy and appending the branch-naming section. `GOVERNANCE.md` and the evidence-gated merge document were also incorporated.
- PR #42 remains based on PR #33. Do not retarget it until #33 merges into `main`; then verify its merge base and exact diff again.
- PR #33, #38, #42, and #43 synchronization used two-parent merge commits; no existing commit was rewritten or force-pushed.
- The branch-name validator is PR-time enforcement, not a ref-creation hook. No bot-generated refs were found.
- The corrective ref `fix/issue-34-commit-identity-committer-elif` now points to the exact PR #35 head commit and is redundant. It may be deleted after PR #35 has successfully merged; do not delete it before then.

## Open issues

- #44 — administrator must inspect exact required branch-protection contexts; rulesets endpoint returned an empty list, while branch-protection reads remain 403 for this integration.
- #41 — branch policy implementation is in PR #42, stacked on #33.
- #34 — commit identity policy implementation is in PR #35; genuine DCO remains.
- #32 — issue-title contract is in PR #33.
- #31 — workstation rehearsals have no actual owner-workstation evidence yet.
- #24 — target-environment E-01–E-07 evidence remains blocked; release stays early development.
