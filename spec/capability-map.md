# Capability Map: Asgard V1

Status: approved (`2026-12-24`)

Every module uses a stable kebab-case id. Dependencies are strictly acyclic (DAG) flowing downward from Layer 4 to Layer 0.

## Modules

| Module id | Crate / Location | Responsibility | Depends on |
| --- | --- | --- | --- |
| `repo-governance` | Root (`Cargo.toml`, `.github/`, `AGENTS.md`, `CONSTRAINTS.md`, `.agents/skills/`, `scripts/`) | Workspace manifest (Rust edition `2024`, `egui`/`eframe 0.38`, latest `TwoUI-Crate` & crates), Windows/Linux CI, modularity/floor scripts, and AI guardrails | — |
| `core-foundation` | `asgard-core` (`meta`, `error`, `catalog/{csc,tac}`, `device/types`) | Centralized branding/meta, base error types, CSC & TAC/IMEI databases, shared domain types (connected device, download-mode snapshot, binary info) | `repo-governance` |
| `galaxy-catalog` | `asgard-core` (`catalog/devices`, `renders`) | Fetch/parse/cache device catalog CSV, search/grouping, and device render fetcher/cache | `core-foundation` |
| `fus-protocol` | `asgard-core` (`crypto`, `xml`, `fus`, `history`) | Auth & FUS XML protocol, parallel AES-NI `.enc4`/`.enc2` decryption + ZIP extraction, build-code decoder, history & changelog parsers (EN/KO) | `core-foundation` |
| `device-bridge` | `asgard-core` (`device/{adb,wireless,wpd,merge}`) | ADB TCP client (`:5037`), telemetry parser, mDNS & QR wireless pairing, Windows WPD/MTP enumeration fallback, device deduplication | `core-foundation` |
| `app-updater` | `asgard-core` (`updater`) | GitHub release check (`nightofnoreturn/Asgard`) and semver comparison | `core-foundation` |
| `download-engine` | `asgard-core` (`download/{planner,throttle,disk,state,worker}`) | Dynamic segment planner, token-bucket speed limiter, atomic resume state (`.asgard-state.json`), disk-space/sparse checks, single-pass CRC32+MD5 verification, worker pool | `core-foundation`, `fus-protocol` |
| `flash-engine` | `asgard-core` (`flash/{slots,config,errors,preflight,reporter,wake_lock,executor}`) | `samloader-odin` integration, slot scanner, `.ini` flash options, preflight safety validation, MD5 verifier, error classification, OS wake lock, flash executor | `core-foundation`, `galaxy-catalog`, `fus-protocol` |
| `ui-shell` | `asgard-app` (`main`, `shell`, `state`, `i18n`, `theme`, `fonts`, `crash`, `widgets/`) | App bootstrap, config persistence, EN/KO localization, TwoUI theming, CJK font fallback, crash/panic handler, shared widgets, drawer & frame shell | `core-foundation`, `app-updater` |
| `ui-browse-download` | `asgard-app` (`pages/browse/`, `pages/downloads`, `windows/download/`, `dialogs/firmware_info`, `tasks/{catalog,download}`) | Browse wizard, global search, region picker, build grid, Firmware Info dialog, Download Manager windows & custom segmented progress bar | `ui-shell`, `galaxy-catalog`, `fus-protocol`, `download-engine` |
| `ui-device-flash` | `asgard-app` (`pages/connected_device/`, `pages/pair_device`, `pages/flash`, `dialogs/flash`, `tasks/{device,flash}`) | Connected Device view (hero, telemetry, download mode), Wireless Pairing page, Flash page, confirmation/safety/error dialogs | `ui-shell`, `galaxy-catalog`, `fus-protocol`, `device-bridge`, `flash-engine` |
| `ui-settings` | `asgard-app` (`pages/settings/`, `pages/about`) | Settings (Root, Advanced, Custom IMEI, Language, Theme, Cache), About, Open Source Licenses, update check UI | `ui-shell`, `galaxy-catalog`, `app-updater` |

## Build Order

```text
Layer 0: repo-governance
   ↓
Layer 1: core-foundation
   ↓
Layer 2: galaxy-catalog, fus-protocol, device-bridge, app-updater
   ↓
Layer 3: download-engine, flash-engine, ui-shell
   ↓
Layer 4: ui-browse-download, ui-device-flash, ui-settings
```

Modules on the same layer are mutually independent and may be implemented sequentially or in parallel once their upstream layers are complete.

## Architectural Fixes vs Archived Prototype

- **Eliminated `adb <-> wpd` cycle:** Shared `ConnectedSamsungDevice`, `DeviceConnectionMode`, `AdbTransport`, and `DownloadModeSnapshot` types live in `core-foundation` (`device/types`), so `device/adb` and `device/wpd` never import each other.
- **Eliminated `error <-> odin` (and `error -> data`) cycle:** Base error types and shared payload structs live in `core-foundation`, while domain-specific flash failure reports stay in `flash-engine` without forcing upward imports from `core-foundation`.
- **Removed unused surface:** Drops the standalone CLI crate (`bloom-cli`), dead config fields (e.g., unused `manual_fw`), legacy sparse page ID gaps, and 40+ over-exported internal helpers that the UI never calls.
- **Neutral terminology:** Internal identifiers and comments describe engineering behavior and protocol invariants only, with zero legacy prototype names or proprietary-imitation references.
