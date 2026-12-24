# Asgard

Cross-platform desktop firmware utility for Samsung Galaxy devices, built in Rust with `egui` and `eframe`.

> Asgard is an independent open-source project licensed under the MIT License and is not affiliated with, endorsed by, or sponsored by Samsung Electronics Co., Ltd.

## Features

- **Browse & Firmware Discovery:** Cached Galaxy device catalog organized by category, lineup, model, and variant; CSC region search; official device render caching; firmware history with decoded build metadata and localized changelogs (English / Korean).
- **Resumable Downloader & Parallel Decrypter:** Segmented multi-connection HTTP range downloads with token-bucket speed limiting, atomic resume state (`.asgard-state.json`), single-pass CRC32/MD5 verification, parallel AES decryption (`.enc4` / `.enc2`), optional ZIP extraction, and dedicated per-job Download Manager windows.
- **Device Bridge & Wireless Pairing:** USB/Wi-Fi ADB detection (`:5037`) with Windows WPD/MTP fallback, physical device deduplication, software/battery/storage/security telemetry, and wireless mDNS + QR or 6-digit pairing code setup.
- **Safe Firmware Flasher:** Download Mode flashing powered by `samloader-odin`, `BL`/`AP`/`CP`/`CSC`/`HOME_CSC` slot scanning, preflight safety checks, per-slot MD5 verification, persisted `.ini` advanced options, wake locks during active writes, structured error recovery dialogs, and explicit confirmation prompts before data-wiping operations.
- **Adaptive UI & Updates:** Light (`#0072DE`) and Dark (`#3E91FF`) adaptive accents with system theme tracking, English/Korean localization, CJK font fallback, crash reporting, About & Open Source Licenses views, and GitHub release update checking.

## Architecture

The workspace is split into two crates with strict downward dependency boundaries:

```text
Asgard/
├── assets/                   # Official vector and PNG application icons
├── crates/
│   ├── asgard-core/          # Pure domain logic, protocols, storage, and I/O (no UI crates)
│   └── asgard-app/           # Native Windows & Linux GUI shell, pages, dialogs, and task runners
├── scripts/
│   ├── check_modularity.py   # Enforces file LOC, function size, and core UI-isolation rules
│   └── check_floor.py        # Diff-scoped hygiene, suppression, and threshold ratchet guard
├── spec/                     # Capability map and V1 specification
├── tasks/                    # Implementation plan and checklist
└── CONSTRAINTS.md            # Quality bar and measured baseline metrics
```

## Verification & CI

All builds, formatting, lints, unit tests, dependency audits, and release artifacts run on GitHub Actions (`windows-latest` and `ubuntu-latest`) via [`.github/workflows/ci.yml`](.github/workflows/ci.yml):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --workspace
cargo audit
python3 scripts/check_modularity.py
python3 scripts/check_floor.py
```

## License & Attributions

Licensed under the MIT License unless otherwise noted. Open-source acknowledgments for `SamloaderKotlin`, `samloader`, `samloader-rs`, `egui-twoui`, `egui`, `eframe`, `Roboto Flex`, and supporting Rust crates are included inside **Settings → About Asgard → Open source licenses**.
