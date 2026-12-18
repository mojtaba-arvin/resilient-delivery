# Agent Instructions

These instructions apply to automated agents and contributors working in this repository. Work only on a clearly scoped GitHub Issue and preserve existing repository policies.

## Repository policy guardrails

Before changing behavior or operational configuration, read [GOVERNANCE.md](GOVERNANCE.md), [SECURITY.md](SECURITY.md), and the relevant [architecture documentation](docs/architecture.md). Follow the release gates in [docs/release-readiness.md](docs/release-readiness.md) before making production-readiness or release claims.

Preserve the repository's existing engineering, security, branch-protection, review, CI, and release policies. Do not weaken or bypass checks or protections to make a change mergeable. Architecture and compatibility changes require an ADR in `docs/adr/`; contributions should use DCO sign-off (`git commit -s`). Never expose secrets or sensitive telemetry. Follow [COMMIT_IDENTITY.md](COMMIT_IDENTITY.md) for author, committer, bot, and co-author attribution; preserve every human contributor's real identity and disclose maintainer-directed AI assistance in the PR description.

## Portable engineering baseline

Read [Engineering Baseline v1](policies/engineering-baseline/v1/README.md) and its [standard](policies/engineering-baseline/v1/STANDARD.md) as the portable minimum. Repository-local controls remain authoritative and take precedence whenever stronger, including `GOVERNANCE.md`, `SECURITY.md`, architecture ADRs, branch policy, CI, commit identity/DCO, and release readiness. The editable target-owned configuration is `.github/engineering-policy.json`; dataset readiness is advisory only (`enabled: false`, `merge_gate: false`) and must never become an ordinary PR merge gate.

## GitHub Issue title convention

Every GitHub Issue title must use this format:

```text
<type>(<scope>): <short, clear description>
```

Use one lowercase Conventional Commit type: `feat`, `fix`, `docs`, `refactor`, `test`, `build`, `ci`, `chore`, `perf`, or `revert`. Use `revert` only when the task explicitly reverts a prior change.

The scope is required, concise, lowercase kebab-case, and identifies the affected domain or component. The description is required, specific, concise, and action-oriented; use the repository's domain vocabulary and avoid vague descriptions such as `updates`, `misc`, or `improvements`.

Keep priority, milestone, epic/feature IDs, command IDs, phase numbers, agent/worker identity, dates, and run metadata in labels, milestones, or the Issue body—not in the title. Do not use bracketed prefixes (such as `[P1]`, `[M3]`, or `[CMD-1700]`), standalone priority codes (such as `P0:` or `P1:`), `Recover:`, `feat(scope): #47 ...` as a substitute for a meaningful description, or agent/worker/supervisor/contributor identity prefixes.

For bookkeeping, use `chore(roadmap): track M3 milestone` for roadmap/milestone tracking and `chore(supervisor): record <repository> supervisor run` for supervisor run ledgers.

When renaming an existing Issue, change only its title. Preserve its number, body, labels, milestone, assignees, state, comments, links, relationships, and PR references. Do not close and recreate an Issue to change its title.

Apply this format to every new Issue and correct nonconforming existing titles without changing their scope or status. Validate titles before dispatch; do not invent a title or scope unsupported by the Issue body. If the type or scope is ambiguous, inspect the Issue goal and acceptance criteria and choose the best-supported category rather than guessing.

See the [shared canonical contract](https://github.com/mojtaba-arvin/commands/blob/main/_shared/issue-title-contract.md).

## Human-authored branch naming policy

Before creating a task branch, create or reuse a real, relevant GitHub Issue in this repository. Use exactly:

```regex
^(main|(feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality)/issue-[0-9]+-[a-z0-9]+(-[a-z0-9]+)*)$
```

`main` is the only exception and must remain the default branch. Task branches use one of the eleven listed prefixes, the real Issue number, and a descriptive lowercase ASCII kebab-case slug. Do not use `work/`, `agent/`, `integration/`, or any other extra prefix; do not encode agent/session/command/date/phase identifiers in branch names.

Validate before pushing:

```sh
node scripts/validate-branch-name.mjs chore/issue-123-descriptive-slug
node --test scripts/validate-branch-name.test.mjs
```

The executable validator and [canonical policy](docs/governance/branch-naming.md) are authoritative. CI validates PR head names after branch creation; it is not a ref-creation hook. Preserve legacy refs and open PR heads unless a separate lossless migration is explicitly authorized. See the [baseline legacy audit](docs/governance/branch-naming-legacy-audit.md).

<!-- github-repository-bootstrap:skill-catalog:start -->
## Bootstrap Agent Skills

The public Bootstrap Agent Skills catalog is at `.agents/skills/README.md`. Load only Skills whose explicit triggers match the current task. This catalog is additive guidance: repository-local instructions, security requirements, privacy rules, and stronger governance always take precedence. Shared Bootstrap updates arrive through reviewed pull requests; never overwrite local customizations.

GitHub operation routing is documented in `.github/agent-capabilities.md`. Keep the complete Gateway routing contract there rather than duplicating it in this file.
<!-- github-repository-bootstrap:skill-catalog:end -->

## Repository-specific Gateway release status

The optional Python/PyPI release capability status for this repository is maintained in [docs/operations/gateway-release-capability.md](docs/operations/gateway-release-capability.md). Gateway installation or qualification does not prove package publication; this document remains authoritative for this repository's release gates.
