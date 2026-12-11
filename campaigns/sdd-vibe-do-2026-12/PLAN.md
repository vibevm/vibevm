# Mode 2 Decomposition Plan (Post-Gate-F) — `sdd-vibe-do-2026-12`

- **Baseline SHA:** `23cc5e649d8cb984c26f38eeecdb392bac09e54b` (`main`)
- **Wave 1 (5 parallel 100% file-disjoint entries on `vibevm-builder-6..10`):**
  - `SDU-01a` (`vibevm-builder-6`, `sdu/SDU-01a`): `vibe change fold` + `vibe specmap [--check] [--with-change]` + `HeldEvaluation::anchor_delta()` + `xtask/src/specmap.rs` + `cli_fold_and_specmap_overlay.rs`.
  - `SDU-01b` (`vibevm-builder-7`, `sdu/SDU-01b`): `vibe init` `sdd_onboarding` + `vibe install` `sdd_projection` (gated on `process_mode`) + dynamic `vibe-workflow/src/diagnose.rs` + `cli_init_sdd_onboarding.rs`.
  - `SDU-02` (`vibevm-builder-8`, `sdu/SDU-02`): `org.vibevm.sdd/bounded@1.0.16` `do-group.md`, `do-group.templates.md`, `rules/routing/{DRIVER-CONTRACT,orca,subagents}.md`, `decomposing.md`.
  - `SDU-03` (`vibevm-builder-9`, `sdu/SDU-03`): `org.vibevm.sdd/vibesdd@1.0.16` 11-skill `vibe-*` suite + byte-identical `references/reference-workday.md`.
  - `SDU-04` (`vibevm-builder-10`, `sdu/SDU-04`): `org.vibevm.sdd/{vibeopenspec,vibespeckit,quickplan}@1.0.16` `vos-do*`, `vsk-do*`, package-root `skills/steward-campaign/SKILL.md`, `steward_home.py` hardening.
- **Wave 2 (after merging `SDU-01a..SDU-04`):**
  - `SDU-05`: Host `1.0.16` refresh, pinned change `sdd-vibe-do-2026-12`, `trinity_1016_do_and_ux.rs`, blind Antigravity subagent E2E verification, `vibe change fold` + `specmap.json` + `vibe change close`.
