# Mode 2 Gate F Cold Entry Review — `sdd-vibe-do-2026-12`

- **Reviewer:** `b8913c8a-9590-485d-9269-bed27d33b2d6`
- **Initial Verdict:** `REVISE` (13 findings `GF-01..GF-13`)
- **Resolution:** All 13 findings incorporated into `CONTRACT.md` (`contract_rev = 2`), `PLAN.md`, and packets `SDU-01a`, `SDU-01b`, `SDU-02`, `SDU-03`, `SDU-04`, `SDU-05`:
  1. `GF-01`: Moved `quickplan` `steward-campaign` to package-root `skills/steward-campaign/SKILL.md` (outside `vibevm/vibespecs/`) with standard YAML frontmatter so `spec_format = "xml"` copies `SKILL.md` verbatim (`SlotFileDisposition::Copied`).
  2. `GF-02`: Removed `vibevm/vibespecs/boot/INDEX.md` from `SDU-04` `Write:`; check package slots via JSON filter excluding `boot_index_missing_entry` + full `vibe check` on scratch installed consumer.
  3. `GF-03`: Gated `sdd_projection.rs` strictly on `project.process_mode` in `{VibeSdd, OpenSpec, SpecKit}` and suppressed during `from_flow::install_and_apply`, iterating per provider × single-agent filter (`"claude"`, `"codex"`, plus existing `.opencode`/`.qwen`/`.pi`).
  4. `GF-04`: Added `crates/vibe-cli/src/commands/install/mod.rs` and `crates/vibe-cli/src/commands/init/{process_plan.rs, from_flow.rs}` to `SDU-01b` `Write:`, hooking `sdd_onboarding` in `process_plan::create` (`!existed && source.is_none()`).
  5. `GF-05`: Scoped `0` `unresolved_references` checks to the 9 flagship `vibesdd` skills (`SDU-03`) and `{vos-do, vos-do-group, vsk-do, vsk-do-group, steward-campaign}` (`SDU-04`), avoiding leading `<dir>/<file>.<ext>` tokens in inline backticks.
  6. `GF-06`: Fixed `AddDoc` `#root` formatting (`format!("{}#root", r.target.trim_end_matches("#root"))`) and walked both `Section.id` and inline/block non-void `Unit.fact` IDs in `HeldEvaluation::anchor_delta()` for Native and Dialect.
  7. `GF-07`: Used `vibe_trace::docscan::host_map` + `to_canonical_bytes` for `[project]` writes, checked `!ratchet::orphans(...).is_empty()`, and updated `xtask/src/specmap.rs` to skip on-disk `specmap.json` byte-comparison when `change.is_some()` and exit `0` when `specmap.toml` is absent.
  8. `GF-08`: Replaced bare prose word checks in `vibespeckit` with exact forbidden CLI/sidecar substrings (`vsk-neon`, `change pin`, `change fold`, `change apply`, `change close`, `coverage --change`, `vibe-change.toml`, `closure.toml`) and included `vos-{bulk-archive,onboard,sync,update}/SKILL.md` in `vibe change fold` updates.
  9. `GF-09`: Required every file under `vibesdd/v1.0.16/skills/<name>/` to match `skill.include` (`diagnose.rs` `L7` rule) and cited existing baseline spec anchors on new `pub` items in `SDU-01a`/`SDU-01b`.
  10. `GF-10`: Used `--path-format=absolute` for rebase `head-name` detection in `steward_home.py` and ordered `UNBORN_HEAD` check after `--is-shallow-repository` so non-Git dirs still raise `NOT_A_REPOSITORY`.
  11. `GF-11`: Replaced absolute untracked check path in `SDU-03` with SHA-256 check (`2ef1919940aa50097e89026bf966eb547aa5d8ed840c45c7699c514208dc4729`), staged clean-room `CLEAN-DO-GROUP-REFERENCE.md` free of pilot tokens, and avoided `worker.md`'s 3-phrase `ECO01_OBLIGATIONS[0]` triple in `DRIVER-CONTRACT.md`.
  12. `GF-12`: Pinned deterministic host change ID `sdd-vibe-do-2026-12` and added `specmap.json` + target spec files to `SDU-05`.
  13. `GF-13`: Split `SDU-01` into file-disjoint `SDU-01a` (`vibevm-builder-6`) and `SDU-01b` (`vibevm-builder-7`), running all 5 Wave 1 entries in parallel across `vibevm-builder-6..10`.
