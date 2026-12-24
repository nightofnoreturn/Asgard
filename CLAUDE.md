Read `AGENTS.md`, `CONSTRAINTS.md`, `spec/capability-map.md`, and `.agents/skills/asgard-architecture/SKILL.md` before writing any code. Do not weaken `CONSTRAINTS.md` to make a change pass.

All architectural boundaries, neutrality rules, localization & adaptive pluralization rules (`crates/asgard-app/locales/*.json`, `crate::i18n::{t, tf, tp}`, no forced translation of untranslatable brand/protocol/legal terms, adaptive pluralization only), modularity ceilings, and CI verification requirements live in `AGENTS.md` and `CONSTRAINTS.md`. Follow them strictly.
