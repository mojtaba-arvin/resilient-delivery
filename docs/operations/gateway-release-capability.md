# Gateway optional Python/PyPI release status

This repository-owned document preserves the target-specific release status formerly embedded in `.github/agent-capabilities.md`. The canonical Gateway routing contract is maintained in `.github/agent-capabilities.md`; this file records only this repository's optional publication state.

## Status

- Status: `RELEASE_NOT_IMPLEMENTED` until the target-specific release workflow, independent `release-approval` Environment, protected tag rules, single-repository Release App, adversarial checks, and exact publication read-back are verified.
- Release workflows are not part of standard task-v1 and must be installed only after explicit user authorization.
- Qualification and approval must bind the exact current protected default-branch SHA; never move or overwrite an existing tag.
- A template, preview, or successful qualification alone does not prove a published release.
