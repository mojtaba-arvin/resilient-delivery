# CI performance baseline and experiments

## Scope and method

This record separates runner queue time from execution time and records full-baseline CI runs on GitHub-hosted Ubuntu runners. It does not treat docs-only runs as comparable to full-baseline runs, and it does not infer a speedup from unlike cache states.

All times below are derived from the GitHub Actions run and job timestamps. Job duration includes setup, cache restore, compilation, tests, and cleanup. The Cargo test step duration includes compilation and is not the test binary's execution time alone.

## Baseline before the Rust cache experiment

| Run | Event / commit | Queue to first job | Full-baseline job | Rust cache step | Cache archive / restore | Cargo test step | Required gate completed |
|---|---|---:|---:|---:|---:|---:|---|
| [#49362995161](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49362995161) | PR / `6787011ee12d24990817fdf2f99be2f7fc4114e5` | 4 s | 358 s | 87 s | 2,391 MB / about 74 s | 182 s | 18:46:51Z |
| [#49456959897](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49456959897) | push / `f3b64a16a350f5dd544175c58bda2699717eb99f` | 1 s | 201 s | 42 s | 2,391 MB / about 31 s | 86 s | 03:44:49Z |

The first run's complete CI critical path (first job start through the required gate) was about 398 seconds; the second was about 225 seconds. Both had short queue waits, so the observed variation is in execution/cache/compile behavior, not evidence of a persistent queue bottleneck.

The Rust cache was a full hit in both runs. Its 2.39 GB archive imposed a measurable restore cost. Cargo test step duration also varied substantially (182 s versus 86 s), despite both cache hits. The tests remain serialized by design; this change does not relax that constraint or remove test coverage.

The web dependency install in the full-baseline sample completed in about 3 seconds. A separate pnpm cache was therefore not added: the observed install is not a demonstrated bottleneck, and adding cache complexity without measured benefit would not follow the CI Optimization policy.

## Experiment: disable Rust incremental compilation

The candidate sets `CARGO_INCREMENTAL=0` consistently for collector compilation in CI and release validation, and changes the shared Rust cache namespace to `rust-collector-no-incremental-v1`. The namespace change prevents reuse of the previous incremental-enabled cache contents.

This is an experiment, not a pre-claimed optimization. Acceptance requires:
- successful exact-candidate full-baseline validation and stable required-check aggregation;
- no change to serialized Rust test execution, security boundaries, release isolation, or supported platform coverage;
- a post-merge default-branch run that populates the new cache, followed by a comparable warm-cache run;
- comparison of archive size, restore/save duration, Rust compile/test step duration, full-baseline critical path, and runner-minutes.

If the smaller cache does not reduce total critical-path or runner cost, or compilation regresses materially, restore the previous cache policy rather than retaining a cosmetic cache-size reduction.

## Unmeasured scenarios

- A multi-sample median/range for equivalent full-baseline PR runs is not yet available.
- Cold-cache behavior under the new namespace is not yet measured.
- The warm-cache result for the new namespace is pending its first protected default-branch cache save.
- No speedup is claimed until these measurements are available.
