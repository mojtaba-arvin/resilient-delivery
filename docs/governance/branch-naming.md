# Branch naming policy

## Canonical human-authored contract

This document and `scripts/validate-branch-name.mjs` define the sole human-authored branch naming policy for this repository.

```regex
^(main|(feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality)/issue-[0-9]+-[a-z0-9]+(-[a-z0-9]+)*)$
```

Allowed task prefixes are exactly: `feat`, `fix`, `test`, `docs`, `refactor`, `perf`, `ci`, `build`, `chore`, `audit`, and `quality`. The only exception is the exact branch name `main`, which is and must remain the repository default branch.

Examples:

- `feat/issue-123-add-audio-ingestion`
- `fix/issue-124-handle-empty-transcript`
- `docs/issue-125-update-contributor-guide`
- `chore/issue-126-refresh-ci-cache`

Names such as `work/*`, `agent/*`, `integration/*`, `release/*`, `hotfix/*`, `master`, and `develop` are not valid for new human-authored branches.

## Issue and slug requirements

Create or reuse a real, relevant GitHub Issue in this repository before creating a task branch. Use the exact numeric Issue number in `issue-<number>`. The remaining slug must be descriptive lowercase ASCII kebab-case. Do not encode agent, command, session, date, phase, or opaque run identifiers in branch names.

## Local validation

Run the dependency-free validator before pushing:

```sh
node scripts/validate-branch-name.mjs chore/issue-126-refresh-ci-cache
node --test scripts/validate-branch-name.test.mjs
```

The validator uses a full-string match and rejects missing Issue numbers/slugs, unsupported prefixes, uppercase, underscores, whitespace, malformed/repeated separators, extra path segments, newlines, and bot-generated names.

## CI enforcement boundary

The `branch-name` job in `.github/workflows/ci.yml` runs for pull requests, validates the actual `github.head_ref`, and is included in the existing `required-checks` aggregate. It checks out the trusted base-branch validator when available and uses the candidate validator only for the initial bootstrap PR, with checkout credentials disabled. The validator's tests run from the same trusted/candidate source.

This is PR-time validation after a branch already exists. It is not a GitHub ref-creation hook and does not prevent arbitrary refs from being created outside a pull request. Do not describe it as pre-creation enforcement.

No bot-generated branch refs were present in the baseline inventory, so no bot exemption is configured. The human validator rejects bot-style names such as `dependabot/*`; if GitHub-generated bot refs are introduced in future, any exception must be narrowly scoped to the authenticated bot identity in CI only, without changing this validator.

## Legacy transition

The baseline inventory is recorded in [branch-naming-legacy-audit.md](branch-naming-legacy-audit.md). The 2026-11-30 snapshot records seven task refs plus `main` and two open PR heads; it also records branch protection state and the relationships of closed PR branches. All observed names in that snapshot comply with the canonical policy. Existing refs and PR heads remain unchanged. Future inventory must be checked live; this audit is a dated snapshot, not an allowlist.

The repository's default branch is already `main` and is protected. No default-branch migration is needed. No protection or ruleset settings were changed.

## Ownership and changes

The validator is the executable source of truth; this document is the human-readable contract. Any future policy change must update the validator, positive/negative tests, this document, the PR workflow, and contributor/agent guidance in one reviewed PR. Do not add target-specific prefixes or exceptions.
