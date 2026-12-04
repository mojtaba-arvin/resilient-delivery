# Commit message policy

This file is the canonical commit-subject contract for this repository. It applies prospectively to pull requests targeting `main`; it does not rewrite or retroactively reject merged history.

## Subject format

```text
<type>(<optional-scope>)<optional-breaking-marker>: <description>
```

Examples:

```text
feat(sdk): add adaptive route selection
fix(collector): preserve committed batches on shutdown
security(auth): reject unsigned policy updates
style(sdk): normalize option naming
spec(telemetry): define retry metadata
ci(workflows): validate every pull request commit
feat(api)!: remove the legacy response field

BREAKING CHANGE: clients must read the replacement field
```

## Deterministic rules

- The type is lowercase and must be one of: `feat`, `fix`, `test`, `docs`, `refactor`, `perf`, `ci`, `build`, `chore`, `revert`, `security`, `style`, `spec`, or `merge`. The less-common `security`, `style`, `spec`, and `merge` types preserve established repository usage.
- Scope is optional. When present, it is lowercase kebab-case and identifies a real component or domain.
- Exactly one space follows the colon; the description is non-empty and has no leading/trailing whitespace.
- The complete subject is at most 100 characters and must not end with a period.
- Generic subjects such as `updates`, `work`, `misc`, `fix stuff`, and `WIP` are rejected.
- Use `!` immediately before the colon for a breaking change. A breaking marker requires a non-empty `BREAKING CHANGE:` footer on a later line explaining the incompatibility. A non-empty footer may also document a breaking change without the marker, but the preferred form uses both.
- The exact GitHub-generated merge subject `Merge pull request #N from owner/branch` is exempt because GitHub generates it.
- A branch-sync subject `Merge main into <exact PR head ref>` is accepted only when the trusted GitHub PR-commits API record contains exactly two distinct, valid 40-character parent SHAs. The trusted workflow supplies the PR's actual head ref; one-parent, malformed, mismatched-branch, and arbitrary merge subjects remain rejected.
- The repository's historical root `Initial commit` is a one-time legacy exception; it is not an allowed subject for new PR commits.

Imperative wording and whether a description is sufficiently meaningful remain editorial review responsibilities; the validator does not pretend to infer either reliably.

## Enforcement

- `scripts/commit-message-policy.mjs` contains the deterministic rules.
- `scripts/validate-commit-message.mjs` validates a local commit-message file.
- `.githooks/commit-msg` invokes that validator. Install it once per clone with:

  ```sh
  git config core.hooksPath .githooks
  ```

  This local hook is advisory and can be bypassed or omitted; CI is the merge-time control. CI also exercises the hook in a disposable Git repository, proving that an invalid subject is rejected and a valid subject is accepted.
- The `commit-message-validation` job in `.github/workflows/ci.yml` checks out the base-branch validator and uses it to validate the PR title and every commit returned by GitHub's paginated PR-commits API. Only the initial bootstrap PR, for which the base branch has no validator yet, uses the candidate copy; subsequent PRs use the trusted base-branch implementation. It runs on PR open, synchronize, reopen, ready-for-review, and title edits. API failures, malformed responses, missing commits, or incomplete pagination fail closed.
- The job is a dependency of the `required-checks` aggregate. The protected `main` branch currently requires `required-checks` and `validate`, so this validation is included in the existing required merge gate; no protection setting is weakened or replaced.

## History and identity

This policy is prospective. The existing merged legacy subject `Fix OTLP gzip ingestion and CI verification` (`71659e1923c9e22eac47685226e8f0024d29e73f`) predates this policy and is grandfathered; do not rewrite it or any other merged/shared history to make old subjects conform. Correct an unmerged subject only on a branch whose ownership and rewrite permission are explicit. Commit-message syntax is separate from authorship, attribution, cryptographic signatures, and DCO: continue following `GOVERNANCE.md` and never fabricate a `Signed-off-by` trailer.
