# Intent: Asgard — V1

Confirmed: `2026-12-24`

## Statement of Intent

- **Outcome:** Build **Asgard**, a clean, modular, release-ready rewrite of every UI-visible feature from the archived prototype inside `d:\Project\bloom\Asgard` (standalone Git repository targeting `https://github.com/nightofnoreturn/Asgard.git`), complete with built-in AI coding guardrails (`AGENTS.md`, `CONSTRAINTS.md`, `.agents/skills/asgard-architecture/SKILL.md`).
- **User:** Windows and Linux desktop users who need a lightweight native Samsung firmware browser, downloader/decrypter, device inspector, and flasher — plus developers and AI coding agents maintaining Asgard long-term.
- **Why now:** The previous prototype reached feature completeness but grew monolithic with experimental leftovers and is now archived; `TwoUI-Crate` now supports `egui 0.38`.
- **Success:** Full feature parity with the archived prototype's UI surface; strict modular acyclic architecture with enforced file-size ceilings; latest dependencies (`egui`/`eframe 0.38`, `TwoUI-Crate`, `samloader-odin`, Rust edition `2024`); zero dead or experimental code; 100% neutral technical comments and identifiers; active AI guardrails in the repository; green `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and Windows + Linux release builds on GitHub Actions CI.
- **Constraint:** The development laptop has no local Rust/MSVC SDK installed — all compilation, linting, and unit-test verification run on GitHub Actions CI; pragmatic use of `egui-twoui` and essential protocol/assets while keeping comments, identifiers, and branding strictly neutral.
- **Out of scope (V1):** New features beyond the previous UI surface; unused or experimental helpers; `asgard-cli`; modifying any file in `d:\Project\bloom` outside `Asgard/`.
