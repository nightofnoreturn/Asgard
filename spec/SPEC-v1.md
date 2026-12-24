# Spec: Asgard — V1

Status: approved (`2026-12-24`)
Capability map: `spec/capability-map.md`
Confirmed intent: `docs/intent/asgard-v1.md`

## Objective

Deliver **Asgard V1**, a clean, modular, stable, cross-platform (Windows & Linux) desktop application providing full feature parity with every UI-visible feature of the archived prototype:

1. **Device Browser & Firmware Discovery:** Browse Samsung Galaxy devices grouped by category/lineup/model/variant (with cached CSV catalog and search), fetch/cache official device renders, pick CSC regions from the embedded database, and browse firmware build history with decoded metadata and localized changelogs (EN/KO).
2. **Firmware Metadata & Verification:** Query FUS servers via embedded auth parameters and TAC/IMEI fallback data, inspect binary details, and verify downloads with single-pass CRC32 + MD5.
3. **Resumable Multi-Connection Downloader & Parallel Decrypter:** Dynamic segmented HTTP range downloads with token-bucket speed limiting, atomic resume state (`.asgard-state.json`), mid-download auth refresh (`401`), disk-space/sparse file checks, parallel AES-NI `.enc4`/`.enc2` decryption, optional ZIP extraction, and dedicated Download Manager windows with segmented progress visualization.
4. **Device Bridge & Telemetry:** Enumerate connected Samsung devices over USB/Wi-Fi ADB (`:5037`) with Windows WPD/MTP fallback for non-debugging USB connections, deduplicate physical devices, parse device/battery/storage telemetry, and support wireless mDNS discovery + QR pairing.
5. **Safe Firmware Flasher (`samloader-odin`):** Scan `BL`/`AP`/`CP`/`CSC`/`HOME_CSC` packages, persist `.ini` flash options, validate preflight safety rules, verify package MD5, classify transport/protocol/flash errors into actionable dialogs, hold OS wake locks during active writes, and run explicit confirmation flows before data-wiping operations.
6. **Shell, Settings & Updates:** 5 top-level pages (`Browse`, `Pair Device`, `Downloads`, `Flash`, `Settings`) plus dynamic connected-device pages, EN/KO localization, Light/Dark/System themes with adaptive accent colors (**Light mode `#0072DE`**, **Dark mode `#3E91FF`**), official app icon sourced from `assets/asgard_icon.svg` (embedded as window/app icon), CJK font fallback, crash/panic reporting, About & Open Source Licenses views, and GitHub release update checking.

## Tech Stack

- **Language:** Rust, `edition = "2024"`, `resolver = "2"`, committed `Cargo.lock`
- **Workspace crates:**
  - `crates/asgard-core` (domain logic, protocols, storage, I/O — zero UI dependencies)
  - `crates/asgard-app` (native desktop GUI binary `asgard-app`)
- **Key dependencies (latest compatible versions):**
  - UI & Windowing: `egui = "0.38"`, `eframe = "0.38"`, `egui-twoui` (`git = "https://github.com/nightofnoreturn/TwoUI-Crate", branch = "main"`), `image = "0.25"`, `rfd = "0.18"`
  - Flashing: `samloader-odin` (`git = "https://github.com/topjohnwu/samloader-rs"`, pinned to verified `v3.0.1` revision `56156d189c5451418bb18b6d646ca0ef6fa4b24d`)
  - Async & HTTP: `tokio = "1"`, `futures-util = "0.3"`, `reqwest = "0.13"` (`native-tls` on Windows, `rustls` on non-Windows)
  - Crypto, Parsing & Compression: `aes = "0.9"`, `md-5 = "0.11"`, `crc32fast = "1.5"`, `rayon = "1.12"`, `roxmltree = "0.21"`, `zip = "9"`, `base64 = "0.23"`, `hex = "0.4"`
  - Serialization & Errors: `serde = "1.0"`, `serde_json = "1.0"`, `thiserror = "2.0"`
  - Dev/Test: `tempfile = "3"`
  - Local Hygiene Tooling: Python `3.15` (used to run `scripts/check_modularity.py` and `scripts/check_floor.py` locally and in CI)

## Commands

Authoritative CI commands (GitHub Actions on `windows-latest` and `ubuntu-latest`):

```text
Format check:    cargo fmt --all -- --check
Lint & types:    cargo clippy --workspace --all-targets -- -D warnings
Unit tests:      cargo test --workspace
Release build:   cargo build --release --workspace
Security audit:  cargo audit (or rustsec/audit-check action)
Modularity gate: python scripts/check_modularity.py
Floor guard:     python scripts/check_floor.py
```

## Project Structure

```text
Asgard/
├── AGENTS.md
├── CLAUDE.md
├── CONSTRAINTS.md
├── Cargo.toml
├── Cargo.lock
├── .gitignore
├── .github/workflows/ci.yml
├── .agents/skills/asgard-architecture/SKILL.md
├── assets/
│   ├── asgard_icon.svg
│   └── asgard_icon.png            (pre-rendered for `eframe::icon_data::from_png_bytes`)
├── docs/intent/asgard-v1.md
├── scripts/
│   ├── check_modularity.py
│   └── check_floor.py
├── spec/
│   ├── capability-map.md
│   └── SPEC-v1.md
├── tasks/                         (created in Phase 2 after spec approval)
└── crates/
    ├── asgard-core/
    │   ├── Cargo.toml
    │   ├── assets/                (auth_param.dat, cscs.csv, tacs.csv)
    │   └── src/
    │       ├── lib.rs
    │       ├── meta.rs
    │       ├── error.rs
    │       ├── updater.rs
    │       ├── renders.rs
    │       ├── crypto.rs
    │       ├── xml.rs
    │       ├── fus.rs
    │       ├── history.rs
    │       ├── catalog/           (mod.rs, csc.rs, tac.rs, devices.rs)
    │       ├── device/            (mod.rs, types.rs, adb.rs, wireless.rs, wpd.rs, merge.rs)
    │       ├── download/          (mod.rs, planner.rs, throttle.rs, disk.rs, state.rs, worker.rs)
    │       └── flash/             (mod.rs, slots.rs, config.rs, errors.rs, preflight.rs, reporter.rs, wake_lock.rs, executor.rs)
    └── asgard-app/
        ├── Cargo.toml
        └── src/
            ├── main.rs
            ├── shell.rs
            ├── state.rs
            ├── i18n.rs
            ├── theme.rs
            ├── fonts.rs
            ├── crash.rs
            ├── widgets/           (mod.rs, progress_bar.rs, ...)
            ├── dialogs/           (mod.rs, firmware_info.rs, flash.rs)
            ├── windows/           (mod.rs, download/...)
            ├── tasks/             (mod.rs, catalog.rs, download.rs, device.rs, flash.rs, updater.rs)
            └── pages/
                ├── mod.rs
                ├── browse/        (mod.rs, steps.rs, search.rs, region.rs, builds.rs)
                ├── connected_device/ (mod.rs, hero.rs, info.rs, download_mode.rs)
                ├── downloads.rs
                ├── pair_device.rs
                ├── flash.rs
                ├── settings/      (mod.rs, root.rs, advanced.rs, dialogs.rs)
                └── about.rs
```

## Code Style

- Small, single-responsibility functions returning explicit `Result<T, AsgardError>` rather than panicking.
- Neutral doc-comments explaining behavior, invariants, and edge cases — never vendor-imitation phrasing.
- Clear separation between pure domain helpers (`asgard-core`) and declarative UI rendering (`asgard-app`).

```rust
/// Normalizes a firmware revision token into its uppercase ASCII form.
///
/// Returns `None` when `raw` is empty after trimming whitespace or contains
/// characters outside `[A-Za-z0-9_.-]`.
pub(crate) fn normalize_build_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let valid = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    valid.then(|| trimmed.to_ascii_uppercase())
}
```

## Testing Strategy

- Colocate unit tests inside `#[cfg(test)] mod tests` blocks (or integration tests under `crates/asgard-core/tests/`).
- Required deterministic coverage in `asgard-core`:
  - CSC/TAC lookups and Galaxy CSV decoding/classification/search
  - FUS XML parsing, build-code decoding, changelog HTML parsing, and One UI version propagation
  - Parallel AES-NI `.enc4`/`.enc2` decryption roundtrip and single-pass CRC32+MD5 verification
  - Segment planner state transitions, resume state atomic roundtrip, and token-bucket rate math
  - ADB `devices`/`getprop`/`mdns` parsing, telemetry extraction, QR session generation, and device deduplication
  - Flash slot scanning, `.ini` persistence roundtrip, preflight safety checks, and error classification
  - Updater semver comparison
- Run full test matrix on Windows and Linux via GitHub Actions CI.

## Boundaries

- **Always:**
  - Read `CONSTRAINTS.md`, `spec/capability-map.md`, and `.agents/skills/asgard-architecture/SKILL.md` before coding.
  - Keep module dependencies acyclic and strictly aligned with `spec/capability-map.md`.
  - Keep comments and identifiers technically neutral.
  - Add unit tests for new deterministic logic in `asgard-core`.
  - Keep `Cargo.lock` committed and updated intentionally.
- **Ask first:**
  - Adding, removing, or changing workspace dependencies or git dependency revisions.
  - Modifying CI workflows or relaxing any threshold in `CONSTRAINTS.md`.
  - Introducing new `unsafe` blocks outside isolated platform modules (`crash.rs`, `disk.rs`, `wake_lock.rs`).
- **Never:**
  - Edit or delete files in `d:\Project\bloom` outside `Asgard/`.
  - Commit secrets, tokens, downloaded firmware archives, or temporary state files.
  - Add `#[allow(...)]`, `todo!()`, `unimplemented!()`, or `#[ignore]` to bypass checks without an approved exception row.
  - Copy monolithic files verbatim from the archived prototype.

## Success Criteria

- Every UI-visible feature from the archived prototype works identically in `asgard-app` (Browse, Firmware Info, Downloads + multi-window manager + resume/decrypt, Pair Device, Connected Device + telemetry + WPD fallback, Flash + preflight/MD5/dialogs, Settings, About, Open Source Licenses, Auto-Updater).
- Zero circular module dependencies and zero UI crate imports inside `asgard-core`.
- Every `.rs` file passes `scripts/check_modularity.py` (`<= 500` prod LOC, `<= 120` LOC/function) and `scripts/check_floor.py` (zero banned terms, suppressions, or stubs).
- GitHub Actions CI passes `fmt`, `clippy -D warnings`, `test`, `audit`, and release builds on both `windows-latest` and `ubuntu-latest`.
- `asgard-core` exposes only symbols actively consumed by `asgard-app` or tests.

## Out of Scope (Deferred to V2)

- New user-facing features beyond feature parity with the archived prototype's UI (avoid scope creep during rewrite).
- `asgard-cli` binary (unused by desktop UI; can be added later as a separate delta spec if needed).
- macOS packaging, notarization, and code signing (V1 targets Windows and Linux desktops).
- Automated visual/screenshot UI regression tests (desktop native rendering harness deferred to V2).

## Resolved Decisions

1. **Adaptive accent colors:** Light mode uses `#0072DE`; Dark mode uses `#3E91FF` (centralized in `asgard-app::theme`).
2. **Official app icon:** `../asgard_icon.svg` is copied into `Asgard/assets/asgard_icon.svg` as the official vector source, accompanied by a pre-rendered `Asgard/assets/asgard_icon.png` embedded as the window/application icon.
3. **Modularity thresholds:** Limits in `CONSTRAINTS.md` are confirmed (`<= 350` soft / `<= 500` hard production LOC per `.rs` file; `<= 80` soft / `<= 120` hard LOC per function).
