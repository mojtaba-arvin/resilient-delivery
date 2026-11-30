# Legacy branch inventory

Snapshot: 2026-11-30 UTC. Repository: `mojtaba-arvin/resilient-delivery`.
Default branch: protected `main`, tip `b6454e5215ff039b4d6464742e0b35df95de4503`.
GitHub returned six refs: five task refs and `main`. All task refs are unprotected.

## Open pull requests

| PR | Head branch | Head SHA | Base | Current disposition |
|---|---|---|---|---|
| [#35](https://github.com/mojtaba-arvin/resilient-delivery/pull/35) | `chore/issue-34-commit-identity-policy` | `f457644fec0c96841cdd69b6f2fec1506d7c38a3` | `main` | Validator correction and regression case included. A CI run inspected on older head `4057efc7` failed commit-message validation because the candidate checkout lacked the expected script. The latest exact head has no verified CI result yet. Genuine DCO sign-off remains outstanding. |
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `ee0ecfffadb35862d8357733c926561a3e70599b` | `main` | Exact-head CI run #46365276339 passed the `required-checks` aggregate and all applicable jobs. Compare reports 13 commits ahead / 1 behind; GitHub reported mergeable=false at last inspection. DCO remains outstanding. |
| [#43](https://github.com/mojtaba-arvin/resilient-delivery/pull/43) | `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | `main` | Exact-head docs-only CI run #46362757551 and workflow syntax run #46362714503 passed. Compare reports 4 commits ahead / 6 behind. Actual target-environment evidence and genuine DCO sign-off remain outstanding. |

## Complete branch inventory

| Branch | Tip SHA | Protected | PR relationship / disposition |
|---|---|---:|---|
| `chore/issue-34-commit-identity-policy` | `f457644fec0c96841cdd69b6f2fec1506d7c38a3` | No | Open PR #35; preserve |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | No | No PR; legacy baseline ref, preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `ee0ecfffadb35862d8357733c926561a3e70599b` | No | Open PR #42; preserve |
| `docs/issue-24-evidence-package-refresh` | `de6337ce942ebb766b4e60de8577f61f7e44cf5e` | No | Open PR #43; preserve |
| `fix/issue-34-commit-identity-committer-elif` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | No | Redundant pointer to a commit included in PR #35; retain until PR #35 merges |
| `main` | `b6454e5215ff039b4d6464742e0b35df95de4503` | Yes | Protected default branch |

## Reconciliation notes

- PR #33 (Issue #32 title convention) merged to `main` as `b6454e5215ff039b4d6464742e0b35df95de4503`; Issue #32 is closed.
- PR #42 was retargeted to `main` after #33 merged. Its prior two-parent reconciliation commit preserved both branch histories. Its latest exact-head CI aggregate passed, but the compare currently reports one commit behind and GitHub's mergeability field was false. Do not treat CI success as proof that the PR is mergeable.
- PR #35's regression test is on current head `f457644f...`. The failed run inspected in this audit checked out older SHA `4057efc7...`; its log showed the commit-message workflow falling back to candidate code and then failing to find `candidate/scripts/check-pr-commit-messages.mjs`. Current `main` does contain that validator, but a fresh exact-head CI result has not been verified.
- PR #43's branch remains documentation-only. It is not target deployment evidence.
- PR #46 and PR #38 were previously merged; their task branches were automatically deleted.
- PR #36 was closed as superseded by PR #43; its old branch is no longer present in the current GitHub branch listing.
- The branch-name validator is PR-time enforcement, not a ref-creation hook. Existing refs were inventoried without renaming or deleting them.
- No existing commits were rewritten or force-pushed. No DCO sign-off was fabricated.

## Open issues

- #44 — administrator must inspect exact required branch-protection contexts; branch-protection reads remain 403 for this integration.
- #41 — branch policy implementation is in PR #42; exact-head required checks passed, mergeability still needs reconciliation.
- #34 — commit identity policy implementation is in PR #35; latest exact-head CI and genuine DCO sign-off remain outstanding.
- #31 — workstation rehearsals have no actual workstation evidence yet.
- #24 — target-environment E-01–E-07 evidence remains blocked; release stays early development.

## Safety boundary

Do not delete the Issue #34 helper ref before PR #35 successfully merges. Do not close #24 or #31 based on CI-only evidence. Do not weaken branch protection or invent contributor attestations.
