# Constraints

Last reviewed: 2026-12-24 by @nightofnoreturn

## Floor (always enforced)

- No new lint or compiler suppressions: `#[allow(dead_code)]`, `#[allow(clippy::...)]`, `#[allow(unused...)]`, `#[allow(warnings)]` without a dated row in the Exceptions table below.
- No unfinished stubs in production code: `todo!()`, `unimplemented!()`, `// TODO`, or empty `Err(_) => {}` arms silently swallowing errors without an explicit reason comment.
- No weakened tests: no `#[ignore]`, no deleted test files, and no removed assertions without an explicit reason in the commit message.
- No secrets, API keys, credentials, or private tokens in source code or logs.
- Neutral technical comments and identifiers only: explain logic, protocol invariants, and edge cases; never reference imitating or cloning vendor UIs or proprietary utilities, and do not introduce banned legacy identifiers (`bloom`, `sesl9`).
- This file (`CONSTRAINTS.md`) must never be weakened to make a change pass.

## Enforced with numbers

| Dimension | Rule | Rationale | Checked by | Runs at |
| --- | --- | --- | --- | --- |
| Formatting | Zero rustfmt diffs | Eliminates style churn in diffs and reviews | `cargo fmt --all -- --check` | CI (every push/PR) |
| Lint & Types | Zero compiler or Clippy warnings/errors | Catches bugs, dead code, and non-idiomatic Rust early | `cargo clippy --workspace --all-targets -- -D warnings` | CI (every push/PR) |
| Unit Tests | 100% passing | Prevents regressions in parsers, state machines, and validators | `cargo test --workspace` | CI (every push/PR) |
| Release Builds | Clean compile on Windows and Linux | Guarantees cross-platform portability across target desktops | `cargo build --release --workspace` | CI (every push/PR) |
| File Modularity | Production LOC per `.rs` file (excluding `#[cfg(test)]`): soft target `<= 350`, hard ceiling `<= 500` | Prevents god-files and forces clean module boundaries | `python scripts/check_modularity.py` | CI & local pre-push |
| Function Size | Single function `<= 120` LOC (soft target `<= 80` LOC) | Keeps logic readable, testable, and easy to review | `python scripts/check_modularity.py` | CI & local pre-push |
| Hygiene & Floor Guard | Zero banned legacy/imitation terms, zero untracked `#[allow(...)]`, `todo!()`, `unimplemented!()`, or `#[ignore]` in diff | Mechanically blocks the common ways code quality erodes | `python scripts/check_floor.py` | CI & local pre-push |
| Dependency Vulnerabilities | Zero high or critical advisories (external database check) | Protects users from known vulnerable crates | `rustsec/audit-check` / `cargo audit` | CI (every push/PR) |

> Note: Asgard is a native desktop application (no browser URL or web bundle). Browser-based checks such as Lighthouse and axe-core are intentionally omitted.
> `scripts/check_modularity.py` and `scripts/check_floor.py` will be added in the `repo-governance` module (Layer 0) and tested against both a clean control and deliberate violations before marking those rows active.

## Measured, not yet enforced

Ratchet metrics: baselines are recorded when the corresponding milestone lands, then held so they do not regress.

| Metric | Baseline | Direction |
| --- | --- | --- |
| `asgard-core` unit test count | 56 (Checkpoint 4, CI run `51516252474`) | must not fall |
| Windows release binary size (`asgard-app.exe`) | 19.48 MiB (20,422,656 bytes; Checkpoint 6, CI run `51538005273`) | monitor / justify growth > 10% |
| Linux release binary size (`asgard-app`) | 37.93 MiB (39,772,944 bytes; Checkpoint 6, CI run `51538005273`) | monitor / justify growth > 10% |

## Exceptions

Max exception lifetime: **90 days**. Every row requires an owner and an expiration date.

| ID | Rule | Path | Reason | Owner | Expires |
| --- | --- | --- | --- | --- | --- |
