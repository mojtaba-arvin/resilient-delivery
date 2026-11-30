# Live branch inventory

**Snapshot:** 2026-11-30 UTC. This is a point-in-time audit taken after PRs #43 and #45 merged and before the current PR #42 inventory refresh commits. The refresh itself advances PR #42; use the live PR head for its current tip.

**Repository:** `mojtaba-arvin/resilient-delivery`

**Default branch:** `main`, tip at snapshot `d2d673699815a63961c30539c1b162d2ac2cacfd`.

## Branch protection

GitHub's branch resource confirms:
- `main` is protected and requires `required-checks` and `validate`, both from GitHub Actions App ID `15368` (`github-actions`).
- Every task branch listed below is unprotected and has no branch-level required status checks.
- No branch protection or ruleset settings were changed by this work.

## Open pull requests

| PR | Head branch | Head SHA at snapshot | Base | Ahead / behind | Status |
|---|---|---|---|---:|---|
| [#42](https://github.com/mojtaba-arvin/resilient-delivery/pull/42) | `chore/issue-41-enforce-branch-naming-rollout` | `a4a670fa93969e1d57c9912335787922dfef9642` | `main` | 21 / 7 | Open. Exact-head CI #46383072489 and workflow syntax #46383072404 passed. Follow-up hardens the validator to prefer trusted base-branch code and refreshes this inventory; new exact-head checks are required. |
| [#47](https://github.com/mojtaba-arvin/resilient-delivery/pull/47) | `chore/issue-34-commit-identity-clean-sync` | `36dc03b4e4bf3cbeebf7016f6bbe0245e5399be6` | `main` | 6 / 11 | Open Draft. Workflow syntax #46380387170 and Commit identity #46380387026 / #46383736435 passed. CI #46380387028 failed at same-run artifact lookup; a fresh run #46383736142 is queued. Earlier pre-documentation head #7a87eded passed CI, workflow syntax, and Commit identity. |

## Complete branch inventory

| Branch | Tip SHA at snapshot | Protected | Ahead / behind | PR relationship / disposition |
|---|---|---:|---:|---|
| `chore/issue-34-commit-identity-clean-sync` | `36dc03b4e4bf3cbeebf7016f6bbe0245e5399be6` | no | 6 / 11 | Open Draft PR #47; clean replacement for superseded PR #35 |
| `chore/issue-34-commit-identity-policy` | `c75d61acad97ed02aa259d53073d9161722fb75f` | no | 27 / 45 | Historical PR #35 line, closed as superseded; preserve |
| `fix/issue-34-commit-identity-committer-elif` | `4057efc7fa2eed53254b8281b28cfdac7e8f0730` | no | 25 / 45 | Earlier helper branch; preserve |
| `chore/issue-41-enforce-branch-naming` | `80d4d25d7df1a0b669f068f4583704b1aa299dfc` | no | 0 / 26 | Legacy baseline, no open PR; preserve |
| `chore/issue-41-enforce-branch-naming-rollout` | `a4a670fa93969e1d57c9912335787922dfef9642` | no | 21 / 7 | Open PR #42; inventory refresh commits advance this ref |
| `ci/issue-49-scope-artifact-read-permission` | `fd9e69a922e2e55bf96e62a860e4c841cdfed578` | no | 4 / 0 | PR #50 closed without merge after the missing-permission hypothesis was not supported; preserve for audit |
| `docs/issue-44-required-check-context-audit` | `2fc586e48d88aaa1692fd8630b35d86e8bb4fcd4` | no | 1 / 11 | PR #48 closed without merge after live branch-protection evidence confirmed the existing documentation; preserve |
| `main` | `d2d673699815a63961c30539c1b162d2ac2cacfd` | yes | 0 / 0 | Protected default branch |

The former `docs/issue-24-evidence-package-refresh` branch was automatically deleted after PR #43 merged. The former `fix/issue-45-github-merge-commit-subjects` branch was automatically deleted after PR #45 merged. No other branch was deleted or renamed.

## Open issues

- [#24 — target-environment production evidence](https://github.com/mojtaba-arvin/resilient-delivery/issues/24): PR #43 merged the durable E-01–E-07 evidence package. All seven target claims remain BLOCKED; real DNS/TLS, target isolation, independent backup/restore, target-hardware performance, runtime security/on-call, and rollback evidence remain outstanding.
- [#31 — workstation readiness rehearsals](https://github.com/mojtaba-arvin/resilient-delivery/issues/31): no task branch and no Stage 0–4 workstation receipts. CI is not substituted for owner-workstation evidence.
- [#34 — commit identity policy](https://github.com/mojtaba-arvin/resilient-delivery/issues/34): open Draft PR #47; fresh exact-head CI remains pending after a run-specific artifact lookup failure. No permission cause is confirmed.
- [#41 — canonical issue-linked branch naming](https://github.com/mojtaba-arvin/resilient-delivery/issues/41): open PR #42; the branch-name gate is included in `required-checks`. A trust-boundary hardening follow-up is in progress.

Closed governance items:
- #44 completed after live verification of protected `main` and its exact required contexts.
- #49 closed as not planned because PR #42's same-run artifact download and Docker build passed without `actions: read`; the original PR #47 artifact lookup failure was not reproducible as a missing-permission defect.
- PR #45 merged; its narrow generated-main-sync commit subject exception fixed the validation failures previously seen on PRs #42 and #43.
- PR #43 merged; its target evidence documentation does not close Issue #24.
- PR #48 and PR #50 closed without merge; their branches were retained.

## Policy and enforcement boundary

The canonical human-authored branch format is:

```regex
^(main|(feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality)/issue-[0-9]+-[a-z0-9]+(-[a-z0-9]+)*)$
```

All observed task branch names in this inventory comply. No bot-generated branch refs were present. The `branch-name` CI job validates the actual PR head name and is included in the existing `required-checks` aggregate. It is PR-time enforcement after branch creation, not a GitHub ref-creation hook. The follow-up makes CI use the trusted base-branch validator once it exists; candidate code is used only for the initial bootstrap PR, with read-only permissions and no `pull_request_target`.

Existing refs are preserved, including stale/superseded Issue #34 helper branches and closed-PR branches. Do not delete, rename, or rewrite them as part of this policy rollout. Future inventory refreshes must query live refs rather than treating this dated snapshot as an allowlist.

## Reconciliation and safety

- PR #45 merged as `d4d4ebe158bed1b749d23b5e9010b56d2bed7eb1`; its branch was automatically deleted.
- PR #43 merged as `d2d673699815a63961c30539c1b162d2ac2cacfd`; its branch was automatically deleted. Issue #24 remains open.
- PR #48 closed without merge; Issue #44 is completed from independently verified branch-protection evidence.
- PR #50 closed without merge; Issue #49 is closed as not planned. No `actions: read` permission change was merged.
- PR #35 remains closed as superseded; its historical branch and helper refs remain preserved.
- `GOVERNANCE.md` recommends DCO sign-off; do not fabricate or backfill `Signed-off-by` trailers. Project governance permits implementer self-review and makes independent specialist review risk-based rather than a universal gate.
- No stable tag, paid infrastructure, external pilot, production deployment, or production-ready claim is authorized by these changes.

**Release boundary:** Resilient Delivery remains EARLY DEVELOPMENT. Do not close #24 or #31 based on repository CI or documentation alone.
