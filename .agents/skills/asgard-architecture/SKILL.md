---
name: asgard-architecture
description: Enforces Asgard's modular architecture, acyclic dependency boundaries, clean-room porting from the archived reference, neutral commenting policy, and anti-boilerplate standards. Use when adding features, porting modules from the parent reference repo, refactoring, decomposing large files, or reviewing code in Asgard.
---

# Asgard Architecture

Follow this workflow whenever modifying or reviewing code inside `Asgard`.

## Step 1: Full-Structure Scan (Mandatory)

Before editing or writing any file:
1. Read `spec/capability-map.md` and `CONSTRAINTS.md`.
2. List the files inside the target crate/module directory and read the module's `mod.rs` (or `lib.rs`) to see existing types, contracts, and exports.
3. Identify the exact module id from `spec/capability-map.md` that owns the change. If a task spans multiple modules, confirm the order follows the DAG bottom-up.

Do not patch the first large file you see without checking whether the logic belongs in a dedicated submodule.

## Step 2: Boundary & DAG Check

Verify every import before writing code:
- Dependencies flow strictly downward: `Layer 4 → Layer 3 → Layer 2 → Layer 1 → Layer 0`.
- **Zero cycles:** If two modules need each other's types, lift the shared data type into `core-foundation` (Layer 1) rather than cross-importing.
- **Core isolation:** `crates/asgard-core` must never import `egui`, `eframe`, `egui-twoui`, `rfd`, or `image`.
- **UI isolation:** `crates/asgard-app/src/pages/` must stay declarative (read state, render widgets, emit actions/dispatch to `tasks/`). Put async/network/USB/disk/crypto orchestration in `crates/asgard-app/src/tasks/` and pure business logic in `crates/asgard-core`.
- **Minimal exports:** Export from `asgard-core/src/lib.rs` only what `asgard-app` or integration tests call.

## Step 3: Decomposition Triggers

Split before a file turns monolithic:
- **Soft trigger:** File reaches ~350 production LOC (excluding `#[cfg(test)]`), or handles more than one distinct responsibility.
- **Hard ceiling:** Never exceed `500` production LOC per file or `120` LOC per function (enforced by `scripts/check_modularity.py`).
- **Canonical directory module layout:** Convert `foo.rs` into `foo/mod.rs` re-exporting focused submodules:
  - Core example: `device/{mod,types,adb,wireless,wpd,merge}.rs`, `download/{mod,planner,throttle,disk,state,worker}.rs`, `flash/{mod,slots,config,errors,preflight,reporter,wake_lock,executor}.rs`.
  - UI example: `pages/browse/{mod,steps,search,region,builds}.rs`, `pages/connected_device/{mod,hero,info,download_mode}.rs`, `dialogs/flash.rs`, `widgets/progress_bar.rs`, `tasks/{mod,catalog,download,device,flash,updater}.rs`.

## Step 4: Clean-Room Porting Protocol (from `../` Reference)

When porting a capability from the archived reference repository in `../`:
1. **Audit UI usage first:** Check what the UI actually consumes. Do not port dead config fields, unused CLI helpers, or speculative abstractions.
2. **Rewrite, never copy verbatim:** Reshape the logic into focused structs and small functions fitting the target module in `spec/capability-map.md`.
3. **Neutralize comments & names:** Replace any legacy identifiers (`bloom`, `sesl9`) and strip any comments referring to imitating vendor UIs or proprietary desktop utilities. Keep comments concise, factual, and focused on engineering logic and protocol invariants.
4. **Centralize constants:** Move app names, repo URLs, cache/state filenames, and storage keys into `asgard-core::meta`.
5. **Add unit tests:** Every parser, decoder, validator, state machine, and error classifier must ship with deterministic unit tests in `#[cfg(test)]` or `tests/`.

## Step 5: Localization & Adaptive Pluralization

- Put all user-visible UI strings in `crates/asgard-app/locales/*.json` (`en.json`, `ko.json`, etc.) and resolve them via `crate::i18n` (`t`, `tf`, `tp`, and `i18n::labels` helpers). Never hardcode English/Korean UI copy or inline `if is_korean` branches in UI files.
- Keep `crates/asgard-core` locale-agnostic; map domain enums and error categories inside `crates/asgard-app/src/i18n/labels.rs`.
- Do **not** force-translate untranslatable brand/product names, firmware/protocol acronyms (`BL`, `AP`, `CP`, `CSC`, `HOME_CSC`, `PIT`, `FUS`, `IMEI`, `TAC`, `MD5`, `CRC32`, `ADB`, `USB`, `Wi-Fi`, `ENC4`, `ENC2`, `IEC 61960`), hardware/model/CSC codes, legal license texts, pre-UI crash fallbacks, or raw diagnostic logs. Omit unchanged terms from non-English locale JSONs so fallback to `en.json` keeps them clean.
- Use adaptive locale-aware pluralization via `i18n::tp(locale, "base.key", count, &[...])` backed by CLDR `PluralCategory::for_locale` instead of hardcoded `n == 1` ternaries. English uses `.one`/`.other`; invariant locales like Korean define `.other` only.

## Step 6: Anti-Boilerplate & Simplicity Check

Before finalizing an edit:
- Remove trivial one-line pass-through wrappers that add no invariant or clarity.
- Deduplicate repeated UI cards/rows/dialogs into shared components under `crates/asgard-app/src/widgets/` or `dialogs/`.
- Handle errors explicitly with `Result` / `thiserror` — never swallow errors with silent `Err(_) => {}` unless the ignore is intentional and documented.
- Use Rust edition `2024` idioms cleanly without unnecessary lifetimes, clones, or `unsafe` blocks (any required platform FFI stays isolated inside a tiny, documented module such as `crash.rs`, `disk.rs`, or `wake_lock.rs`).

## Step 7: Pre-Handoff Verification Checklist

- [ ] Every modified/added file belongs to the intended module id in `spec/capability-map.md`
- [ ] No upward or cyclic `use crate::...` imports introduced
- [ ] Every `.rs` file stays `<= 500` production LOC (target `<= 350`) and every function stays `<= 120` LOC (target `<= 80`)
- [ ] Zero new `#[allow(...)]`, `todo!()`, `unimplemented!()`, `#[ignore]`, or empty silent `Err(_) => {}`
- [ ] Zero banned legacy or proprietary-imitation terms in code or comments
- [ ] All user-visible UI strings live in `crates/asgard-app/locales/*.json` and use `crate::i18n::{t, tf, tp}`; untranslatable terms are omitted/untouched for fallback, and count-based copy uses adaptive `i18n::tp`
- [ ] `asgard-core/src/lib.rs` exports only items actively used by `asgard-app` or tests
- [ ] Focused unit tests (including `i18n` parity and pluralization tests when locales change) added/updated
- [ ] Local Python checks run when available (`python scripts/check_modularity.py`, `python scripts/check_floor.py`); note clearly that Cargo checks run on GitHub Actions CI when no local Rust SDK is installed
