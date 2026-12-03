# Dependency audit notes

## pin-project-lite

The collector lockfile intentionally pins `pin-project-lite 0.2.19`.

The upstream maintainer's changelog for 0.2.19 (2026-12-02) states that this release fixes parser bugs that could accept syntax rejected by `pin-project`, including a case that violated Rust's pin drop guarantee and cases that allowed checks to be bypassed. The same changelog explicitly marks 0.2.18, 0.2.17, and 0.2.16 as yanked because of bugs fixed in 0.2.19.

- Upstream changelog: https://github.com/taiki-e/pin-project-lite/blob/main/CHANGELOG.md
- Registry index entry: https://github.com/rust-lang/crates.io-index/blob/master/pi/n-/pin-project-lite

The 0.2.19 registry record is non-yanked and its checksum is recorded in `collector/Cargo.lock`. The transitive dependency requirement accepts the 0.2.x release line; this lockfile update changes only the resolved `pin-project-lite` package and does not broaden the dependency graph intentionally.

Keep the repository's `cargo audit --deny warnings` gate intact. Do not suppress yanked-package warnings or add a new advisory ignore to accommodate this dependency. Re-run the audit, Rust formatting, Clippy, tests, release build, and the exact-head CI after lockfile changes.
