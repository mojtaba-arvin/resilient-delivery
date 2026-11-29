# Legacy branch inventory

Snapshot: 2026-11-29 UTC. Repository: `mojtaba-arvin/resilient-delivery`.
Default branch: `main`. Default-branch tip at audit time: `80d4d25d7df1a0b669f068f4583704b1aa299dfc`.

GitHub's branches endpoint returned five refs. Protection metadata is reported directly by GitHub: `main` is protected; the four task refs are not protected. The inventory contained no bot-generated refs.

## Open pull requests

All four open PR heads matched the canonical naming contract and target `main`. They were preserved without renaming or retargeting:

| PR | Head branch | Head SHA | Base | Disposition |
|---|---|---|---|---|
| [#33](https://github.com/mojtaba-arvin/resilient-delivery/pull/33) | `docs/issue-32-issue-title-contract` | `ab54dd45d3feb39e94366be9b32883b1f37b9438` | `main` | Compliant; preserve |
| [#35](https://github.com/mojtaba-arvin/resilient-delivery/pull/35) | `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | `main` | Compliant; preserve |
| [#36](https://github.com/mojtaba-arvin/resilient-delivery/pull/36) | `docs/issue-24-target-evidence-package` | `0270d992026daa1e920359f09849fd0eae9e94e3` | `main` | Compliant; preserve |
| [#38](https://github.com/mojtaba-arvin/resilient-delivery/pull/38) | `docs/issue-37-evidence-gated-merge` | `2384fc73d1cf72f68b83eddfac63270a554d8416` | `main` | Compliant; preserve |

PR #33 already adds the root `AGENTS.md` and Issue-title convention. This branch-policy PR is intentionally stacked on PR #33's head to extend that same file without creating a conflicting second add-file change. Its base must be reconciled to `main` after PR #33 merges; do not lose the dependency or duplicate the Issue-title change.

## Complete branch inventory

| Branch | Current tip SHA | Protected | Classification / disposition |
|---|---|---:|---|
| `chore/issue-34-commit-identity-policy` | `5359dbccd45005b5e6b4e6754b194693aeb1236e` | No | Compliant; open PR #35 head; preserve |
| `docs/issue-24-target-evidence-package` | `0270d992026daa1e920359f09849fd0eae9e94e3` | No | Compliant; open PR #36 head; preserve |
| `docs/issue-32-issue-title-contract` | `ab54dd45d3feb39e94366be9b32883b1f37b9438` | No | Compliant; open PR #33 head and dependency base; preserve |
| `docs/issue-37-evidence-gated-merge` | `2384fc73d1cf72f68b83eddfac63270a554d8416` | No | Compliant; open PR #38 head; preserve |
| `main` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | Yes | Default/protected branch; only exception; preserve |

## Disposition

- All four open PR heads and all existing task branches are compliant with the new policy.
- No branch or PR was renamed, deleted, or retargeted.
- No bot exemption was needed or added.
- The default branch is already `main`; no migration was needed.
- This is a baseline snapshot. New refs and PRs must be validated against live GitHub state.
