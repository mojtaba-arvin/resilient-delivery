# Contributing

## Before creating a branch

1. Read [GOVERNANCE.md](GOVERNANCE.md), [SECURITY.md](SECURITY.md), and the relevant architecture and release-readiness documentation.
2. Create or reuse a real, relevant GitHub Issue in this repository.
3. Create the task branch using the exact Issue number and validate it before pushing.

The only accepted human-authored format is:

```text
<type>/issue-<number>-<lowercase-kebab-case-slug>
```

Allowed types: `feat`, `fix`, `test`, `docs`, `refactor`, `perf`, `ci`, `build`, `chore`, `audit`, `quality`. The only exception is the default branch named exactly `main`.

Examples:

- `feat/issue-123-add-audio-ingestion`
- `fix/issue-124-handle-empty-transcript`
- `docs/issue-125-update-contributor-guide`

Run before pushing:

```sh
node scripts/validate-branch-name.mjs <branch-name>
node --test scripts/validate-branch-name.test.mjs
```

Do not use `work/`, `agent/`, `integration/`, or other extra prefixes, or encode agent/session/command/date/phase identifiers in branch names. The [canonical policy](docs/governance/branch-naming.md) defines the exact regex, CI boundary, and legacy transition.

## Commits and pull requests

- Contributors should use DCO sign-off (`git commit -s`) as recommended by `GOVERNANCE.md`; never fabricate or add a sign-off that the contributor cannot truthfully attest to.
- Preserve the real identity and authorship of human contributors. Follow the repository's commit-identity policy when it is merged; do not rewrite historical commits or use bot identities for maintainer-directed work.
- Keep each PR scoped to its Issue and preserve unrelated work.
- Include a concise summary, tests/CI evidence, and relevant security/data-integrity boundaries.
- Disclose maintainer-directed AI assistance in the PR description.
- Never claim independent review, passing CI, merge, or release without exact evidence.
- Do not bypass branch protection, required checks, or merge queues.

Architecture and compatibility changes require an ADR in `docs/adr/`. Security issues belong in the private vulnerability reporting channel, not public Issues.
