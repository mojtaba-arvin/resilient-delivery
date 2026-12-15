# CI performance baseline and experiments

## Scope and method

This record separates runner queue time from execution time and records full-baseline CI runs on GitHub-hosted Ubuntu runners. It does not treat docs-only runs as comparable to full-baseline runs, and it does not infer a speedup from unlike cache states.

All times below are derived from the GitHub Actions run and job timestamps. Job duration includes setup, cache restore, compilation, tests, and cleanup. The Cargo test step duration includes compilation and is not the test binary's execution time alone.

## Baseline before the Rust cache experiment

| Run | Event / commit | Queue to first job | Full-baseline job | Rust cache step | Cache archive (MiB) / restore | Cargo test step | Required gate completed |
|---|---|---:|---:|---:|---:|---:|---|
| [#49362995161](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49362995161) | PR / `6787011ee12d24990817fdf2f99be2f7fc4114e5` | 4 s | 358 s | 87 s | 2,391 MiB / about 74 s | 182 s | 18:46:51Z |
| [#49456959897](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49456959897) | push / `f3b64a16a350f5dd544175c58bda2699717eb99f` | 1 s | 201 s | 42 s | 2,391 MiB / about 31 s | 86 s | 03:44:49Z |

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
- New archive: 2,497,669,868 bytes (about 2,382 MiB), approximately 0.4% smaller than the prior 2,507,298,959-byte (2,391 MiB) archive.
- Cache upload ran from 08:08:05.596Z to 08:08:55.232Z (about 50 seconds).
- The full-baseline job ran from 07:21:27.120Z to 08:08:56.420Z (about 47m29s). The run passed, but this cold-cache result is not comparable to the prior warm-cache baselines.
- The serialized Rust test contract, full validation, and required-check aggregation were preserved.

This observation does not demonstrate a cache-size or execution-time improvement. It is the cache-population checkpoint only; no speedup is claimed.

### Required follow-up measurement

- Collect at least one comparable warm-cache full-baseline run on the same runner class and unchanged CI policy.
- Compare cache restore/save duration, Rust compile/test step duration, full-baseline critical-path wall time, and runner-minutes.
- Separate queue time from execution time and report sample count and variability.
- If comparable warm-cache results show material regression or no useful total-cost benefit, restore the previous cache policy through a reviewed PR. Do not make an unmeasured rollback.

## Measurement limitations

- The no-incremental experiment has two warm-cache samples; the observed range is wide enough that no causal speedup can be claimed from this small sample.
- The previous-policy comparison has one pre-experiment main sample and one post-rollback main sample; results are consistent but are not a large-sample benchmark.
- Queue/provisioning time is reported separately from job execution time. Runner-to-run variance remains material.

## Warm-cache follow-up and rollback decision — 2026-12-15

The no-incremental policy was measured on the same GitHub-hosted Ubuntu x64 runner class with full-baseline scope and the same Rust toolchain. Queue/provisioning time is excluded from job execution time.

| Sample | Source / run | Rust cache | Restore | Cargo test | Release build | Full-baseline job |
|---|---|---:|---:|---:|---:|---:|
| Previous policy, main | [#49456959897](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49456959897) | 2,507,298,959 B | ~43 s | ~87 s | ~12 s | ~197 s |
| No-incremental, PR | [#49509417334](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49509417334) | 2,497,669,868 B | ~41 s | ~82 s | ~11 s | ~192 s |
| No-incremental, main | [#49511058795](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49511058795) | 2,497,669,868 B | ~82 s | ~186 s | ~14 s | ~355 s |

The two no-incremental warm samples vary widely: full-baseline execution ranges from ~192 to ~355 seconds and Cargo test from ~82 to ~186 seconds. The prior-policy sample is ~197 seconds. The no-incremental cache is only about 0.4% smaller, and its restore time is not consistently better. The first namespace-migration cache miss [#49487213211](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49487213211) took ~47m29s to complete and uploaded about 2.50 GB.

**Conclusion:** the measurements do not show a repeatable, useful total-cost benefit from disabling incremental compilation. The cache-policy experiment was reverted through reviewed PR [#217](https://github.com/mojtaba-arvin/resilient-delivery/pull/217). This restores the previous `rust-collector` cache namespace so the existing incremental-enabled cache can be reused. Rust tests remain serialized, all selected checks remain enabled, and no test coverage or security boundary is weakened.

Do not claim a speedup from the small difference between the two best no-incremental samples; the observed run-to-run variance is much larger.

## Rollback verification on protected main — 2026-12-15

- PR [#217](https://github.com/mojtaba-arvin/resilient-delivery/pull/217) merged as `a8f3ea15c8eaa5da2b0e70463cb693047142bcec`.
- Exact-main full-baseline CI [#49514053339](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49514053339) passed; workflow syntax [#49514053330](https://github.com/mojtaba-arvin/resilient-delivery/actions/runs/49514053330) passed.
- The old cache key `v0-rust-rust-collector-Linux-x64-4a0700be-87f45919` was restored as a full match.
- Restored archive: 2,507,298,959 bytes (~2,391 MiB); restore about 51 s.
- Cargo test: about 68 s; release build: about 11 s; full-baseline job execution: about 189 s.
- This is consistent with the pre-experiment main sample (~197 s) and the PR rollback validation (~199 s). The old cache is warm and reusable; no performance gain is claimed.

Issue #212's measurement and rollback acceptance is complete: the no-incremental policy was removed, the previous cache was restored, and exact-main CI verified the restored key without weakening any checks.
