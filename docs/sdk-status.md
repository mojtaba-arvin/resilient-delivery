# SDK implementation and release status

This matrix separates code that exists from cross-SDK conformance evidence and package publication. An implemented SDK is not automatically conformance-verified or published.

| SDK | Implementation | Cross-SDK conformance | Publication |
|---|---|---|---|
| Web | Implemented | Pending Issue #175; shared Web adapter and real-collector E2E are being added | Not published as a standalone package |
| Node.js | Implemented | Pending Issue #175; shared Node adapter is being added | Private workspace package; not published to npm |
| Python | Implemented | Pending Issue #175; shared Python adapter is being added | Not published to PyPI |
| Go | Implemented; PR #174 merged | Pending Issue #175; shared Go adapter is being added | Go module not published |
| Android | Planned | Not applicable yet | Not published |
| iOS | Planned | Not applicable yet | Not published |

## State transition rules

- **Implemented:** SDK source and its SDK-specific unit tests are present in the repository.
- **Conformance-verified:** all applicable v1 shared cases pass for all implemented adapters, runtime-specific non-applicability is documented, the real-collector E2E case passes, and CI publishes an exact-source compatibility report.
- **Published:** a separate release decision authorizes registry publication, provenance, signing, versioning, and release automation. A passing conformance report does not authorize publication.

The compatibility report records the candidate PR head, checkout commit, source blob SHAs for each SDK, conformance-suite version, runtime versions, selected and skipped cases, and real-collector E2E status. Do not mark an SDK conformance-verified without that artifact.
