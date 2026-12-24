Read CONSTRAINTS.md, spec/capability-map.md, and .agents/skills/asgard-architecture/SKILL.md before writing any code. Do not weaken CONSTRAINTS.md to make a change pass.

# AGENTS.md — Asgard

This file defines mandatory operating rules for every AI coding agent and contributor working in `Asgard`.

## 1. Mandatory Pre-Edit Protocol

Before proposing or making any code change:
1. Read `CONSTRAINTS.md` and `spec/capability-map.md`.
2. Inspect the target module directory and its sibling files so you understand existing types, conventions, and helpers.
3. Verify dependency direction against the Capability Map DAG (Layer 4 → 3 → 2 → 1 → 0). Never introduce upward or cyclic imports.
4. Search for existing helpers, error types, widgets, and localization strings before adding new ones.

## 2. Modularity & Anti-Spaghetti Rules

- **`asgard-core` stays UI-free:** Never import `egui`, `eframe`, `egui-twoui`, `rfd`, or `image` inside `crates/asgard-core`.
- **UI pages stay declarative:** Files under `crates/asgard-app/src/pages/` render state and dispatch commands to `tasks/`. Never perform HTTP requests, raw TCP sockets, USB/ADB calls, crypto, or heavy disk I/O directly inside UI render functions.
- **Split proactively:** Start splitting a file into a directory module (`mod.rs` + focused submodules) when production code approaches `350` LOC; never exceed the `500` LOC hard ceiling enforced in `CONSTRAINTS.md`.
- **Keep functions small:** Aim for `<= 80` LOC per function; never exceed `120` LOC.
- **Minimal public API surface:** Only re-export from `crates/asgard-core/src/lib.rs` the items actually consumed by `asgard-app` or integration tests. Prefer private or `pub(crate)` visibility everywhere else.
- **Single source of branding/metadata:** App name, version, repository URLs, state filename, and storage keys live in `asgard-core::meta`. Never scatter hardcoded app names or URLs across modules.

## 3. Neutral Commenting & Naming Policy

- Write comments only to explain engineering behavior, protocol invariants, state transitions, and non-obvious edge cases.
- Keep all identifiers, doc-comments, inline comments, and commit messages strictly technical and neutral.
- Never write comments claiming or implying imitation/cloning of vendor UIs or proprietary desktop utilities.
- Do not introduce banned legacy identifiers (`bloom`, `sesl9`).

## 4. Reference Code Policy

- The parent workspace (`../`, i.e., `d:\Project\bloom`) is a **read-only historical reference**.
- Do not edit or delete files outside `Asgard/`.
- Never copy monolithic files verbatim from `../`. Audit what the UI actually uses, discard dead or experimental code, decompose cleanly into the target module in `spec/capability-map.md`, write neutral technical comments, and add focused unit tests.

## 5. Verification Policy

- This development laptop does **not** have a local Rust/MSVC SDK toolchain installed.
- GitHub Actions CI (`nightofnoreturn/Asgard`) is the authoritative gate for `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo audit`, and Windows + Linux release builds.
- When `scripts/check_modularity.py` and `scripts/check_floor.py` are present, run them locally before committing/pushing. Never claim a Cargo command passed locally unless it was actually executed.

## 6. Project Skills

- For architecture, porting, refactoring, feature additions, or code review, read and follow `.agents/skills/asgard-architecture/SKILL.md`.
