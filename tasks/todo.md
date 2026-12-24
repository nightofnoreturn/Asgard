# Task Checklist: Asgard V1

Source plan: `tasks/plan.md`
Source spec: `spec/SPEC-v1.md`
Capability map: `spec/capability-map.md`

Every task keeps edits small (`<= 5` files where practical, split immediately if a file exceeds 350 prod LOC), includes deterministic verification, and respects `CONSTRAINTS.md`.

---

## Phase 0 — Layer 0: `repo-governance`

### Task 1: Workspace manifest and smoke-compile stub crates
**Description:** Create the Rust edition `2024` workspace manifest pinning the latest compatible dependencies (`egui`/`eframe 0.38`, `TwoUI-Crate` `main`, `samloader-odin v3.0.1` rev `56156d189c5451418bb18b6d646ca0ef6fa4b24d`, `rayon 1.12`, `tokio 1`, `reqwest 0.13`, etc.) and minimal compiling stub crates for `asgard-core` and `asgard-app`.

**Acceptance criteria:**
- [x] `Cargo.toml` defines workspace members `crates/asgard-core` and `crates/asgard-app`, `edition = "2024"`, `resolver = "2"`, and clean `Asgard` metadata.
- [x] `crates/asgard-core` has zero UI dependencies (`egui`, `eframe`, `egui-twoui`, `rfd`, `image`).
- [x] `crates/asgard-app` builds a minimal `eframe` window smoke stub referencing `asgard-core` and `egui-twoui`.

**Verification:**
- [x] CI check (at Checkpoint 0): `cargo clippy --workspace --all-targets -- -D warnings` and `cargo build --release --workspace` succeed on Windows and Linux.
- [x] Manual check: confirm no legacy identifiers appear in manifests or stubs.

**Dependencies:** None

**Files likely touched:**
- `Cargo.toml`
- `crates/asgard-core/Cargo.toml`
- `crates/asgard-core/src/lib.rs`
- `crates/asgard-app/Cargo.toml`
- `crates/asgard-app/src/main.rs`

**Estimated scope:** Medium (5 files)

### Task 2: Official icon assets and GitHub Actions CI workflow
**Description:** Copy the official vector icon from `../asgard_icon.svg` into `assets/asgard_icon.svg`, generate `assets/asgard_icon.png` for runtime embedding (`eframe::icon_data::from_png_bytes`), and author `.github/workflows/ci.yml` covering Windows and Linux builds plus formatting, linting, tests, Python guards, and dependency auditing.

**Acceptance criteria:**
- [x] `assets/asgard_icon.svg` matches `../asgard_icon.svg` exactly and `assets/asgard_icon.png` is a valid square RGBA PNG icon.
- [x] `.github/workflows/ci.yml` runs on `windows-latest` and `ubuntu-latest` executing `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `python scripts/check_modularity.py`, `python scripts/check_floor.py`, `cargo audit` (or `rustsec/audit-check`), and `cargo build --release --workspace`.
- [x] Release artifacts are uploaded cleanly per OS without bundling temporary firmware files.

**Verification:**
- [x] CI run on Checkpoint 0 executes all steps green on both `windows-latest` and `ubuntu-latest`.
- [x] Manual check: verify `assets/asgard_icon.png` dimensions and readability.

**Dependencies:** Task 1

**Files likely touched:**
- `assets/asgard_icon.svg`
- `assets/asgard_icon.png`
- `.github/workflows/ci.yml`

**Estimated scope:** Small (3 files)

### Task 3: Modularity and floor guard scripts
**Description:** Implement `scripts/check_modularity.py` (enforcing `<= 500` hard / `<= 350` soft production LOC per `.rs` file excluding `#[cfg(test)]`, and `<= 120` hard / `<= 80` soft LOC per function) and `scripts/check_floor.py` (diff-scoped guard checking banned legacy/imitation terms, `#[allow(...)]`, `todo!()`, `unimplemented!()`, `#[ignore]`, deleted test files, and weakened `CONSTRAINTS.md` rules, exiting `0`/`1`/`2`).

**Acceptance criteria:**
- [x] `scripts/check_modularity.py` skips `#[cfg(test)]` test code accurately and fails non-zero on hard-limit violations.
- [x] `scripts/check_floor.py` handles new/untracked files, reports rule + file:line without leaking secret values, and fails `2` on git errors (never treating errors as clean).
- [x] Both scripts run cleanly under Python 3.15 on Windows and Linux.

**Verification:**
- [x] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass on clean workspace.
- [x] Local negative test: confirm both scripts fail non-zero against temporary deliberate violations (then remove test fixtures).

**Dependencies:** None

**Files likely touched:**
- `scripts/check_modularity.py`
- `scripts/check_floor.py`

**Estimated scope:** Small (2 files)

### Checkpoint 0: Governance & Fail-Fast CI
- [x] Local Python guards pass (`check_modularity.py`, `check_floor.py`).
- [x] Initial commit created and pushed to `https://github.com/nightofnoreturn/Asgard.git` with `Cargo.lock` committed.
- [x] GitHub Actions CI green on both `windows-latest` and `ubuntu-latest` confirming `egui 0.38`, `TwoUI-Crate`, and `samloader-odin v3.0.1` resolve and compile cleanly.
- [ ] Review CI output with user before starting Phase 1.

---

## Phase 1 — Layer 1: `core-foundation`

### Task 4: Centralized metadata, base error types, and shared domain structs
**Description:** Create `meta.rs` (app name, version, repo/release URLs, storage/state/cache filenames), `error.rs` (base `AsgardError` and `Result` without upward imports from `flash` or `catalog` cycles), `device/types.rs` (shared device connection, battery, transport, and download-mode snapshot structs), `catalog/mod.rs` (shared binary info types), and wire them in `crates/asgard-core/src/lib.rs`.

**Acceptance criteria:**
- [ ] Zero references to legacy names or URLs outside `meta.rs`.
- [ ] Shared types break the old `adb <-> wpd` and `error <-> odin` cycles completely.
- [ ] Unit tests cover key helper methods (e.g., battery status parsing, transport inference, device identity key).

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass.

**Dependencies:** Checkpoint 0

**Files likely touched:**
- `crates/asgard-core/src/meta.rs`
- `crates/asgard-core/src/error.rs`
- `crates/asgard-core/src/device/types.rs`
- `crates/asgard-core/src/catalog/mod.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Medium (5 files)

### Task 5: Embedded core assets and CSC/TAC lookup modules
**Description:** Copy essential reference assets (`auth_param.dat`, `cscs.csv`, `tacs.csv`) from `../crates/bloom-core/assets/` into `crates/asgard-core/assets/` and implement clean, tested `catalog/csc.rs` and `catalog/tac.rs` lookup modules.

**Acceptance criteria:**
- [ ] Asset files match reference bytes cleanly and are embedded via `include_bytes!` / `include_str!`.
- [ ] `CscDb` and `ImeiDb` provide lookup, search, and deterministic TAC-based IMEI generation matching UI needs without dead helpers.
- [ ] Unit tests verify CSC search/country resolution and TAC/IMEI checksum generation.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Task 4

**Files likely touched:**
- `crates/asgard-core/assets/auth_param.dat`
- `crates/asgard-core/assets/cscs.csv`
- `crates/asgard-core/assets/tacs.csv`
- `crates/asgard-core/src/catalog/csc.rs`
- `crates/asgard-core/src/catalog/tac.rs`

**Estimated scope:** Medium (5 files)

### Checkpoint 1: Foundation
- [ ] Local Python guards pass.
- [ ] CI green (`fmt`, `clippy -D warnings`, `test`) on Windows and Linux.
- [ ] Confirm zero upward/cyclic imports inside `asgard-core`.

---

## Phase 2 — Layer 2: Independent Core Modules

### Task 6: `galaxy-catalog` (device catalog & render cache)
**Description:** Implement `catalog/devices.rs` (UTF-16LE/UTF-8 CSV decode, Galaxy classification, lineup/model grouping, indexed search, cache persistence) and `renders.rs` (render variant resolution, URL normalization, PNG disk cache), splitting submodules if approaching 350 prod LOC.

**Acceptance criteria:**
- [ ] Catalog parsing, category/tab classification, search, and cache roundtrip match all UI Browse requirements.
- [ ] Render cache key generation and cache clearing use centralized paths from `meta.rs`.
- [ ] Files remain `<= 500` prod LOC (split `catalog/devices/` if needed) with unit tests covering CSV decoding, classification, search, and cache roundtrips.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Checkpoint 1

**Files likely touched:**
- `crates/asgard-core/src/catalog/devices.rs`
- `crates/asgard-core/src/renders.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Medium (3 files; split into subdirectory if > 350 prod LOC)

### Task 7: `fus-protocol` Part 1 (`crypto.rs`, `xml.rs`, `fus.rs`)
**Description:** Implement embedded-auth white-box key handling, parallel AES-NI `.enc4`/`.enc2` decryption with bounded memory, ZIP extraction (`crypto.rs`), FUS XML request/response parsing (`xml.rs`), and the async FUS HTTP client with nonce/auth refresh and binary fallback (`fus.rs`).

**Acceptance criteria:**
- [ ] Supports `.enc4` and `.enc2` parallel decryption and extraction cleanly without excessive RAM spikes.
- [ ] `fus.rs` handles HTTP `401` token refresh cleanly without async recursion bugs.
- [ ] Unit tests cover crypto key/decrypt roundtrips, XML parsing, and error mapping.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Checkpoint 1

**Files likely touched:**
- `crates/asgard-core/src/crypto.rs`
- `crates/asgard-core/src/xml.rs`
- `crates/asgard-core/src/fus.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Medium (4 files; split `crypto/` if > 350 prod LOC)

### Task 8: `fus-protocol` Part 2 (`history.rs`) and `app-updater` (`updater.rs`)
**Description:** Implement `history.rs` (build-code decoder, `version.xml` parser, EN/KO changelog URL & HTML parsing, version propagation) and `updater.rs` (GitHub release fetch pointing to `meta::GITHUB_RELEASES_API` / `nightofnoreturn/Asgard` and semver comparison).

**Acceptance criteria:**
- [ ] Build decoding, downgrade comparison, history parsing, and EN/KO changelog extraction match UI needs with neutral technical comments.
- [ ] `updater.rs` uses URLs from `meta.rs` and compares semver cleanly.
- [ ] Unit tests cover build decoding, changelog HTML parsing, version propagation, and semver edge cases.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Task 7

**Files likely touched:**
- `crates/asgard-core/src/history.rs`
- `crates/asgard-core/src/updater.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Small (3 files; split `history/` if > 350 prod LOC)

### Checkpoint 2: Catalog, FUS & Updater
- [ ] Local Python guards pass.
- [ ] CI green (`fmt`, `clippy -D warnings`, `test`) on Windows and Linux.

### Task 9: `device-bridge` Part 1 (`adb.rs`, `telemetry.rs`, `wireless.rs`)
**Description:** Decompose the old 1,959-LOC `adb.rs` cleanly into `device/adb.rs` (binary discovery, TCP `:5037` protocol client, device list/shell/reboot commands), `device/telemetry.rs` (`getprop`, battery QR/capacity, storage info parsers), and `device/wireless.rs` (mDNS listing/parsing, QR pairing session generation, pair+connect helpers).

**Acceptance criteria:**
- [ ] Each file stays well under 500 prod LOC (target `<= 350`) and functions stay `<= 120` LOC.
- [ ] No imports from `device/wpd.rs` — depends only on `device/types.rs`.
- [ ] Unit tests cover `adb devices`, `getprop`, battery/capacity parsing, mDNS parsing, and QR session generation.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Checkpoint 1

**Files likely touched:**
- `crates/asgard-core/src/device/adb.rs`
- `crates/asgard-core/src/device/telemetry.rs`
- `crates/asgard-core/src/device/wireless.rs`

**Estimated scope:** Medium (3 files)

### Task 10: `device-bridge` Part 2 (`wpd.rs`, `merge.rs`, `mod.rs`)
**Description:** Implement `device/wpd.rs` (Windows MTP/WPD enumeration fallback with clean non-Windows stub, keeping unsafe Win32 COM calls isolated and documented), `device/merge.rs` (deduplicating USB ADB > Wi-Fi ADB > Unauth ADB > WPD devices and top-level `scan_connected_samsung_devices`), and `device/mod.rs`.

**Acceptance criteria:**
- [ ] Zero cycle between `adb.rs` and `wpd.rs`.
- [ ] Compiles cleanly on both Windows (`wpd` active) and Linux (no-op stub) with zero `#[allow(dead_code)]`.
- [ ] Unit tests cover WPD PnP path/serial extraction and deduplication precedence rules.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass on Windows and Linux.

**Dependencies:** Task 9

**Files likely touched:**
- `crates/asgard-core/src/device/wpd.rs`
- `crates/asgard-core/src/device/merge.rs`
- `crates/asgard-core/src/device/mod.rs`

**Estimated scope:** Medium (3 files)

### Checkpoint 3: All Layer 2 Modules Complete
- [ ] Local Python guards pass.
- [ ] CI green (`fmt`, `clippy -D warnings`, `test`) on both Windows and Linux.

---

## Phase 3 — Layer 3: Engines & UI Shell

### Task 11: `download-engine` Part 1 (`planner.rs`, `throttle.rs`, `disk.rs`, `state.rs`)
**Description:** Decompose the old 1,437-LOC `downloader.rs` into focused submodules: `download/planner.rs` (dynamic segment splitting/claiming), `download/throttle.rs` (token-bucket speed limiter), `download/disk.rs` (isolated Win32 free-space/filesystem/sparse FFI + cross-platform fallback), and `download/state.rs` (types, `DownloadHandle`, atomic `.asgard-state.json` persistence, filename derivation).

**Acceptance criteria:**
- [ ] Resume state filename comes from `meta.rs` (`.asgard-state.json` / `.asgard-state.tmp`).
- [ ] Each file stays `<= 350`–`500` prod LOC with zero `#[allow(...)]`.
- [ ] Unit tests cover segment planning, rate-limiter calculations, state atomic roundtrip, and filename derivation.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes on Windows and Linux.

**Dependencies:** Checkpoint 2

**Files likely touched:**
- `crates/asgard-core/src/download/planner.rs`
- `crates/asgard-core/src/download/throttle.rs`
- `crates/asgard-core/src/download/disk.rs`
- `crates/asgard-core/src/download/state.rs`

**Estimated scope:** Medium (4 files)

### Task 12: `download-engine` Part 2 (`worker.rs`, `mod.rs`, `lib.rs`)
**Description:** Implement `download/worker.rs` (dynamic HTTP range workers, chunk timeouts, retry backoff, mid-download `401` auth refresh, single-pass CRC32+MD5 verification, decryption/extraction handoff, progress snapshot pumping), `download/mod.rs`, and wire required exports in `lib.rs`.

**Acceptance criteria:**
- [ ] Partial files are never deleted on transient network errors or pauses.
- [ ] Single-pass CRC32+MD5 verification and pause/cancel responsiveness preserved cleanly.
- [ ] File modularity limits pass with zero oversized functions.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass.

**Dependencies:** Task 11

**Files likely touched:**
- `crates/asgard-core/src/download/worker.rs`
- `crates/asgard-core/src/download/mod.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Small (3 files)

### Task 13: `flash-engine` Part 1 (verify `samloader-odin v3.0.1`, `slots.rs`, `config.rs`, `preflight.rs`, `errors.rs`)
**Description:** Inspect upstream `samloader-rs` (`v3.0.1` rev `56156d189c5451418bb18b6d646ca0ef6fa4b24d`) APIs first, then implement `flash/slots.rs` (BL/AP/CP/CSC/HOME_CSC scanning & selection), `flash/config.rs` (`.ini` persistence), `flash/preflight.rs` (safety checks & binary/model extraction), and `flash/errors.rs` (error classification into actionable reports).

**Acceptance criteria:**
- [ ] Error classification matches `samloader-odin v3.0.1` `error.rs` variants cleanly without hacks or deprecated calls.
- [ ] Zero upward imports into `asgard-core::error` (avoids the old `error <-> odin` cycle).
- [ ] Unit tests cover slot scanning, HOME_CSC vs CSC wipe detection, `.ini` roundtrip, preflight validation, and error classification.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` passes.

**Dependencies:** Checkpoint 2, Checkpoint 3

**Files likely touched:**
- `crates/asgard-core/src/flash/slots.rs`
- `crates/asgard-core/src/flash/config.rs`
- `crates/asgard-core/src/flash/preflight.rs`
- `crates/asgard-core/src/flash/errors.rs`

**Estimated scope:** Medium (4 files)

### Task 14: `flash-engine` Part 2 (`reporter.rs`, `wake_lock.rs`, `executor.rs`, `mod.rs`, `lib.rs` audit)
**Description:** Implement `flash/reporter.rs` (progress adapter matching `samloader-odin v3.0.1` `progress.rs`/`FlashEvent`), `flash/wake_lock.rs` (isolated OS sleep inhibition for Windows/Linux), `flash/executor.rs` (device probe, reboot, MD5 verifier, safe flash orchestrator), `flash/mod.rs`, and audit `crates/asgard-core/src/lib.rs` exports so only UI-consumed items are public.

**Acceptance criteria:**
- [ ] Flash progress/event adapter compiles cleanly against `samloader-odin v3.0.1` on Windows and Linux.
- [ ] `wake_lock.rs` isolates platform FFI cleanly with Drop restoration guarantees.
- [ ] `lib.rs` exposes a minimal, intentional public API with zero unused legacy re-exports.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass on Windows and Linux.

**Dependencies:** Task 13

**Files likely touched:**
- `crates/asgard-core/src/flash/reporter.rs`
- `crates/asgard-core/src/flash/wake_lock.rs`
- `crates/asgard-core/src/flash/executor.rs`
- `crates/asgard-core/src/flash/mod.rs`
- `crates/asgard-core/src/lib.rs`

**Estimated scope:** Medium (5 files)

### Checkpoint 4: `asgard-core` Complete
- [ ] Local Python guards pass across all of `asgard-core`.
- [ ] CI green (`fmt`, `clippy -D warnings`, `test`, `audit`) on Windows and Linux.
- [ ] Record baseline `asgard-core` unit test count in `CONSTRAINTS.md` ratchet table.

### Task 15: `ui-shell` Part 1 (`state.rs`, `i18n.rs`, `theme.rs`, `fonts.rs`, `crash.rs`)
**Description:** Build core UI shell modules cleanly: `state.rs` (clean `AppConfig` without dead `manual_fw`, contiguous `AppPage` IDs, UI state structs), `i18n.rs` (EN/KO translation helpers), `theme.rs` (adaptive accent Light `#0072DE` / Dark `#3E91FF` + `egui-twoui` theme sync), `fonts.rs` (CJK fallback loader), and `crash.rs` (isolated Win32 SEH handler + panic hook).

**Acceptance criteria:**
- [ ] `theme.rs` applies `#0072DE` in Light mode and `#3E91FF` in Dark mode consistently.
- [ ] `state.rs` drops dead prototype fields and uses storage keys from `asgard_core::meta`.
- [ ] Every module stays under 500 prod LOC with neutral comments and zero `#[allow(...)]`.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

**Dependencies:** Checkpoint 4

**Files likely touched:**
- `crates/asgard-app/src/state.rs`
- `crates/asgard-app/src/i18n.rs`
- `crates/asgard-app/src/theme.rs`
- `crates/asgard-app/src/fonts.rs`
- `crates/asgard-app/src/crash.rs`

**Estimated scope:** Medium (5 files)

### Task 16: `ui-shell` Part 2 (`widgets/`, `shell.rs`, `main.rs`)
**Description:** Create shared neutral widgets (`widgets/mod.rs`, `widgets/progress_bar.rs` with segmented bar and smooth gradient animation using neutral identifiers), `shell.rs` (navigation drawer, page router, snackbar, locked veil), and `main.rs` (embeds `assets/asgard_icon.png` as app/window icon, installs crash/panic hook & fonts, starts eframe).

**Acceptance criteria:**
- [ ] No vendor-imitation or legacy identifiers (`sesl9`, `bloom`) anywhere in widget names or comments.
- [ ] Window icon embeds `assets/asgard_icon.png` cleanly via `eframe::icon_data::from_png_bytes`.
- [ ] `main.rs` stays tiny (bootstrap only, no 1,000-line `App::ui`).

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo build --release --workspace` succeeds on Windows and Linux.

**Dependencies:** Task 15

**Files likely touched:**
- `crates/asgard-app/src/widgets/mod.rs`
- `crates/asgard-app/src/widgets/progress_bar.rs`
- `crates/asgard-app/src/shell.rs`
- `crates/asgard-app/src/main.rs`

**Estimated scope:** Medium (4 files)

### Checkpoint 5: `ui-shell` Compiles & Boots
- [ ] Local Python guards pass.
- [ ] CI green (`fmt`, `clippy -D warnings`, `test`, release builds) on Windows and Linux.

---

## Phase 4 — Layer 4: UI Feature Modules

### Task 17: `ui-browse-download` Part 1 (`pages/browse/`)
**Description:** Port the Browse experience into focused submodules under `crates/asgard-app/src/pages/browse/`: `mod.rs` (page entry & navigation transitions), `steps.rs` (categories, tab subcategories, lineups, models, variants), `search.rs` (global search & bottom search bar), `region.rs` (inline CSC picker & default region dialog), and `builds.rs` (selected device build grid & lower-binary dialog).

**Acceptance criteria:**
- [ ] Declarative rendering only — async catalog/build fetches dispatch through `tasks/catalog.rs`.
- [ ] All 5 files remain `<= 350`–`500` prod LOC and reuse shared theme/i18n/widget helpers.
- [ ] Full EN/KO label parity for Browse flows.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo clippy --workspace --all-targets -- -D warnings` passes (wired cleanly in Task 18/21).

**Dependencies:** Checkpoint 5

**Files likely touched:**
- `crates/asgard-app/src/pages/browse/mod.rs`
- `crates/asgard-app/src/pages/browse/steps.rs`
- `crates/asgard-app/src/pages/browse/search.rs`
- `crates/asgard-app/src/pages/browse/region.rs`
- `crates/asgard-app/src/pages/browse/builds.rs`

**Estimated scope:** Medium (5 files)

### Task 18: `ui-browse-download` Part 2 (Firmware Info, Downloads & tasks)
**Description:** Implement `dialogs/firmware_info.rs`, `pages/downloads.rs`, `windows/download/mod.rs` (split into `tabs.rs` if approaching 350 prod LOC, reusing `widgets/progress_bar.rs`), `tasks/catalog.rs`, and `tasks/download.rs`.

**Acceptance criteria:**
- [ ] Supports starting, pausing, resuming, canceling, speed-limiting, and viewing completed downloads across dedicated windows.
- [ ] Download manager window reuses `widgets/progress_bar.rs` with zero duplicated gradient/bar math.
- [ ] No blocking I/O or HTTP calls in UI render functions.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.

**Dependencies:** Task 17

**Files likely touched:**
- `crates/asgard-app/src/dialogs/firmware_info.rs`
- `crates/asgard-app/src/pages/downloads.rs`
- `crates/asgard-app/src/windows/download/mod.rs`
- `crates/asgard-app/src/tasks/catalog.rs`
- `crates/asgard-app/src/tasks/download.rs`

**Estimated scope:** Medium (5 files)

### Task 19: `ui-device-flash` Part 1 (Connected Device, Pair Device & device tasks)
**Description:** Implement `pages/connected_device/` (`mod.rs`, `hero.rs` for official render / fallback splash hero, `info.rs` for telemetry, download-mode info, and What's New dialog), `pages/pair_device.rs` (wireless mDNS + QR pairing UI), and `tasks/device.rs` (ADB scan, mDNS scan, wireless pair, render fetch, update check).

**Acceptance criteria:**
- [ ] Preserves connected device inspection, telemetry display, Download mode info, update check, and QR wireless pairing.
- [ ] Each file remains `<= 500` prod LOC (split `info.rs` further if needed).
- [ ] Neutral comments and adaptive `#0072DE` / `#3E91FF` accent styling applied consistently.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo clippy --workspace --all-targets -- -D warnings` passes.

**Dependencies:** Checkpoint 5

**Files likely touched:**
- `crates/asgard-app/src/pages/connected_device/mod.rs`
- `crates/asgard-app/src/pages/connected_device/hero.rs`
- `crates/asgard-app/src/pages/connected_device/info.rs`
- `crates/asgard-app/src/pages/pair_device.rs`
- `crates/asgard-app/src/tasks/device.rs`

**Estimated scope:** Medium (5 files)

### Task 20: `ui-device-flash` Part 2 (Flash page, Flash dialogs & flash tasks)
**Description:** Implement `pages/flash.rs` (slot pickers, CSC mode toggle, device status, options, logs), `dialogs/flash.rs` (entry notice, Download-mode notice, unlock advanced options, reboot confirm, wipe-data countdown dialog using neutral wording, help modal, preflight/MD5/error/CSC-choice/reset/completion dialogs), `dialogs/mod.rs`, `tasks/flash.rs`, and `tasks/mod.rs`.

**Acceptance criteria:**
- [ ] All Flash safety dialogs and countdown confirmation work identically with neutral technical naming (no vendor-named dialog labels).
- [ ] `dialogs/flash.rs` stays under 500 prod LOC (split into `dialogs/flash/` if approaching 350 prod LOC).
- [ ] Flash operations execute solely in `tasks/flash.rs` backed by `asgard_core::flash`.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass.
- [ ] CI check: `cargo clippy --workspace --all-targets -- -D warnings` passes.

**Dependencies:** Task 19

**Files likely touched:**
- `crates/asgard-app/src/pages/flash.rs`
- `crates/asgard-app/src/dialogs/flash.rs`
- `crates/asgard-app/src/dialogs/mod.rs`
- `crates/asgard-app/src/tasks/flash.rs`
- `crates/asgard-app/src/tasks/mod.rs`

**Estimated scope:** Medium (5 files)

### Task 21: `ui-settings`, final shell wiring & `README.md`
**Description:** Implement `pages/settings/` (`mod.rs`, `root.rs`, `advanced.rs` including Custom IMEI, Language, Theme, Cache management), `pages/about.rs` (About & Open Source Licenses referencing `meta.rs`), and `tasks/updater.rs`; finish wiring all pages/dialogs/windows into `shell.rs` and `pages/mod.rs`, and add a concise, neutral `README.md`.

**Acceptance criteria:**
- [ ] All 5 top-level pages (`Browse`, `Pair Device`, `Downloads`, `Flash`, `Settings`) plus dynamic Connected Device pages, dialogs, and Download Manager windows are reachable from `shell.rs`.
- [ ] `About` and `Open Source Licenses` properly credit upstream open-source projects using neutral factual attribution and `Asgard` repo URLs.
- [ ] `README.md` accurately describes Asgard V1 features, build/CI flow, and credits.

**Verification:**
- [ ] Local check: `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass across the entire repository.
- [ ] CI check: full Windows + Linux workflow passes (`fmt`, `clippy -D warnings`, `test`, `audit`, release binaries).

**Dependencies:** Task 18, Task 20

**Files likely touched:**
- `crates/asgard-app/src/pages/settings/mod.rs`
- `crates/asgard-app/src/pages/settings/root.rs`
- `crates/asgard-app/src/pages/settings/advanced.rs`
- `crates/asgard-app/src/pages/about.rs`
- `crates/asgard-app/src/tasks/updater.rs`
- *(Wiring follow-up in same milestone: `crates/asgard-app/src/pages/mod.rs`, `crates/asgard-app/src/shell.rs`, `README.md`)*

**Estimated scope:** Medium (5 core files + 3 small wiring/doc updates)

### Checkpoint 6: Asgard V1 Release Readiness
- [ ] All tasks 1–21 complete and checked off.
- [ ] `python scripts/check_modularity.py` and `python scripts/check_floor.py` pass cleanly.
- [ ] GitHub Actions CI green on both `windows-latest` and `ubuntu-latest` (`fmt`, `clippy -D warnings`, `test`, `audit`, release build + artifacts).
- [ ] Record Windows and Linux release binary sizes in `CONSTRAINTS.md` ratchet table.
- [ ] Verify every Success Criterion in `spec/SPEC-v1.md` is met with zero banned terms or unused exports.
