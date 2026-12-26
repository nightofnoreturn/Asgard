# Asgard

Just combining zacharee's, topjohnwu's samloader-rs, some UI portings from tribalfs's, and my additional features to bring you new, seamless Galaxy flashing experience. XD 

> Asgard is an independent open-source project licensed under the MIT License and is not affiliated with, endorsed by, or sponsored by Samsung Electronics Co., Ltd.

## Features

- **Firmware Download:** Get your Galaxy's firmware with such ease (no file hosted, everything through Samsung's server).
- **Parallel Decrypter and Sequential Download:** Written in Rust, your download will complete faster. Say good bye to corrupted files! (since they got their checksum checked)
- **Device Manager (almost):** You can connect your Galaxy into this app with ADB! If you connect it, you can check your firmware version, battery health, and much more. (I planned to add more but I need idea, lol)
- **Guided Firmware Flasher:** Scared with technician's tool? Rest assured. Asgard's flasher is powered by topjohnwu's samloader-rs and friendly designed for everyone, even for first-timer or experts.
- **Familiar UI:** Asgard's UI is adapting One UI Design System from tribalfs's One UI and SESL9 components.

## Architecture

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
