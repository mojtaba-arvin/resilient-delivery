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

The merged policy sets `CARGO_INCREMENTAL=0` consistently for collector compilation in CI and release validation, and changes the shared Rust cache namespace to `rust-collector-no-incremental-v1`. The namespace change prevents reuse of the previous incremental-enabled cache contents.

### First protected-main cache-population run

- Source: `55df9674f27ee32493d4ffff20b4e6e7e85deeb7`.
- Full-baseline CI: [run #49487213211](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49487213211); required-check aggregation passed.
- Workflow syntax: [run #49487213205](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49487213205); passed.
- The new Rust cache namespace had no reusable entry. The cache action cleaned the target directory and populated a new cache.
- New archive: 2,497,669,868 bytes (about 2,498 MB), approximately 4.5% larger than the prior 2,391 MB archive.
- Cache upload ran from 08:08:05.596Z to 08:08:55.232Z (about 50 seconds).
- The full-baseline job ran from 07:21:27.120Z to 08:08:56.420Z (about 47m29s). The run passed, but this cold-cache result is not comparable to the prior warm-cache baselines.
- The serialized Rust test contract, full validation, and required-check aggregation were preserved.

This observation does not demonstrate a cache-size or execution-time improvement. It is the cache-population checkpoint only; no speedup is claimed.

### Required follow-up measurement

- Collect at least one comparable warm-cache full-baseline run on the same runner class and unchanged CI policy.
- Compare cache restore/save duration, Rust compile/test step duration, full-baseline critical-path wall time, and runner-minutes.
- Separate queue time from execution time and report sample count and variability.
- If comparable warm-cache results show material regression or no useful total-cost benefit, restore the previous cache policy through a reviewed PR. Do not make an unmeasured rollback.

## Unmeasured scenarios

- A multi-sample median/range for equivalent full-baseline PR runs is not yet available.
- The warm-cache result for the new namespace is pending; the first protected-main run above populated the new cache.
- No speedup is claimed until comparable warm-cache measurements are available.
