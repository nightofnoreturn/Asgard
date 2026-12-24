# Implementation Plan: Asgard V1

Source spec: `spec/SPEC-v1.md`
Capability map: `spec/capability-map.md`
Constraints: `CONSTRAINTS.md`
Task list: `tasks/todo.md`

## Overview

Asgard V1 is a clean, modular, cross-platform (Windows & Linux) rewrite of all UI-visible features from the archived Bloom prototype inside `d:\Project\bloom\Asgard`. The implementation proceeds strictly bottom-up across the 5 layers defined in `spec/capability-map.md`: starting with fail-fast workspace scaffolding, official icon assets, CI, and Python quality guards (Layer 0), followed by shared foundation types and embedded assets (Layer 1), independent core domain modules (Layer 2), engines and UI shell (Layer 3), and declarative UI feature modules (Layer 4). Every phase ends at a verification checkpoint backed by local Python checks and GitHub Actions CI.

## Architecture Decisions

- **Strict acyclic DAG:** Module ownership and import direction follow `spec/capability-map.md` (`Layer 4 → 3 → 2 → 1 → 0`). Shared device, download-mode snapshot, and binary metadata types live in `core-foundation`, eliminating the archived prototype's `adb <-> wpd` and `error <-> odin` cycles.
- **Adaptive accent colors:** Light mode `#0072DE` and Dark mode `#3E91FF` are centralized in `asgard-app::theme` (never scattered across pages).
- **Official icon pipeline:** `assets/asgard_icon.svg` serves as the vector source (copied from `../asgard_icon.svg`), and `assets/asgard_icon.png` is pre-rendered for embedding at runtime via `eframe::icon_data::from_png_bytes`.
- **Upstream `samloader-odin v3.0.1`:** Pinned to verified commit `56156d189c5451418bb18b6d646ca0ef6fa4b24d`. Before writing `flash-engine` (Task 13), inspect upstream `progress.rs`, `error.rs`, `session.rs`, and `flash.rs` directly so adapters match the exact `v3.0.1` API.
- **Two-tier verification loop:** Local Python 3.15 executes `scripts/check_modularity.py` and `scripts/check_floor.py` before every push; GitHub Actions CI (`windows-latest` + `ubuntu-latest`) is the authoritative gate for `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo audit`, and `cargo build --release --workspace`.
- **Clean-room neutrality:** Zero legacy identifiers (`bloom`, `sesl9`) and zero vendor-imitation phrasing; comments document engineering behavior, invariants, and edge cases only.
- **Reproducible app builds:** `Cargo.lock` is committed and tracked intentionally.

## Task List Index

Detailed acceptance criteria, verification commands, dependencies, and file lists live in `tasks/todo.md`.

### Phase 0 — Layer 0: `repo-governance`
- **Task 1:** Workspace manifest & smoke-compile stub crates (`Cargo.toml`, `asgard-core`, `asgard-app`)
- **Task 2:** Official icon assets (`asgard_icon.svg`, `asgard_icon.png`) & Windows/Linux CI workflow
- **Task 3:** Local/CI modularity and floor guard scripts (`check_modularity.py`, `check_floor.py`)
- **Checkpoint 0:** Governance & Fail-Fast CI (initial commit/push; green Win+Linux smoke build & `Cargo.lock` resolution)

### Phase 1 — Layer 1: `core-foundation`
- **Task 4:** Centralized metadata, base error types, and shared device/catalog structs
- **Task 5:** Embedded core assets (`auth_param.dat`, `cscs.csv`, `tacs.csv`) and CSC/TAC lookup modules
- **Checkpoint 1:** Foundation green on local Python guards & CI

### Phase 2 — Layer 2: Independent Core Modules
- **Task 6:** `galaxy-catalog` (device catalog CSV/search/cache & device render fetcher/cache)
- **Task 7:** `fus-protocol` Part 1 (`crypto.rs`, `xml.rs`, `fus.rs`)
- **Task 8:** `fus-protocol` Part 2 (`history.rs`) & `app-updater` (`updater.rs`)
- **Checkpoint 2:** Catalog, FUS & Updater green on local guards & CI
- **Task 9:** `device-bridge` Part 1 (`adb.rs`, `telemetry.rs`, `wireless.rs`)
- **Task 10:** `device-bridge` Part 2 (`wpd.rs`, `merge.rs`, `mod.rs`)
- **Checkpoint 3:** All Layer 2 modules complete and green on Win+Linux CI

### Phase 3 — Layer 3: Engines & UI Shell
- **Task 11:** `download-engine` Part 1 (`planner.rs`, `throttle.rs`, `disk.rs`, `state.rs`)
- **Task 12:** `download-engine` Part 2 (`worker.rs`, `mod.rs`, `lib.rs` exports)
- **Task 13:** `flash-engine` Part 1 (verify `samloader-odin v3.0.1` API; `slots.rs`, `config.rs`, `preflight.rs`, `errors.rs`)
- **Task 14:** `flash-engine` Part 2 (`reporter.rs`, `wake_lock.rs`, `executor.rs`, `mod.rs`, minimal `lib.rs` export audit)
- **Checkpoint 4:** `asgard-core` complete; record baseline unit test count in `CONSTRAINTS.md`
- **Task 15:** `ui-shell` Part 1 (`state.rs`, `i18n.rs`, `theme.rs`, `fonts.rs`, `crash.rs`)
- **Task 16:** `ui-shell` Part 2 (`widgets/mod.rs`, `widgets/progress_bar.rs`, `shell.rs`, `main.rs`)
- **Checkpoint 5:** `ui-shell` compiles and boots cleanly on Win+Linux CI

### Phase 4 — Layer 4: UI Feature Modules
- **Task 17:** `ui-browse-download` Part 1 (`pages/browse/{mod,steps,search,region,builds}.rs`)
- **Task 18:** `ui-browse-download` Part 2 (`dialogs/firmware_info.rs`, `pages/downloads.rs`, `windows/download/mod.rs`, `tasks/{catalog,download}.rs`)
- **Task 19:** `ui-device-flash` Part 1 (`pages/connected_device/{mod,hero,info}.rs`, `pages/pair_device.rs`, `tasks/device.rs`)
- **Task 20:** `ui-device-flash` Part 2 (`pages/flash.rs`, `dialogs/{flash,mod}.rs`, `tasks/{flash,mod}.rs`)
- **Task 21:** `ui-settings` & final wiring (`pages/settings/{mod,root,advanced}.rs`, `pages/about.rs`, `tasks/updater.rs`, route wiring in `shell.rs`, `README.md`)
- **Checkpoint 6:** Asgard V1 Release Readiness (full CI green, release binary sizes recorded in `CONSTRAINTS.md`, all Success Criteria verified)

## Risks and Mitigations

| Risk | Impact | Mitigation |
| --- | --- | --- |
| `samloader-odin v3.0.1` API differences vs archived `v3.0.0` (`progress.rs`, `error.rs`, `session.rs`, `flash.rs`) | High | Inspect upstream `v3.0.1` source directly before coding `flash-engine` (`source-driven-development`); validate compile early via CI |
| `egui 0.38` breaking changes (e.g., removed `Visuals::code_bg_color`, viewport/icon APIs) | Medium | Run smoke-compile binary with `egui 0.38` + `TwoUI-Crate` at Checkpoint 0 before writing full UI pages |
| No local Rust/MSVC SDK on laptop (slower compile feedback) | Medium | Run Python modularity/floor guards locally first, batch clean slices per checkpoint, and confirm every checkpoint in CI before advancing layers |
| Subtle edge cases lost when rewriting Bloom (Win32 WPD COM, FUS `401` token refresh, Odin wake lock & preflight) | High | Port deliberately with focused unit tests in `asgard-core` and cross-check every invariant against `../crates/bloom-core` |

## Open Questions

None — all open questions were resolved and recorded in `spec/SPEC-v1.md` (`## Resolved Decisions`).
