# Mode 1 Audit Scope — `sdd-vibe-do-2026-12`

- **Baseline Revision:** `23cc5e649d8cb984c26f38eeecdb392bac09e54b` (`main`)
- **Target Slot Version:** `1.0.16` in-place (owner directive: `1.0.16` is not yet released; update `1.0.16` packages in place while keeping historical `<= 1.0.15` slots immutable).

## In Scope
1. **Canonical Reference Workday Specification:**
   - Fold the verbatim reference story (`campaigns/sdd-vibe-do-2026-12/REFERENCE-WORKDAY.md`) into `vibevm/vibespecs/design/sdd-reference-workday.md` and `org.vibevm.sdd/vibesdd@1.0.16` via pinned native `vibe change`.
2. **Flag-Free Agent-First UX & Short `vibe-*` Skill Suite in `org.vibevm.sdd/vibesdd@1.0.16`:**
   - Rename `vibesdd-*` skills in `v1.0.16` to `vibe` (compass/router), `vibe-change`, `vibe-build`, `vibe-fold` (replacing `vibesdd-review-fold`), `vibe-inspect`, `vibe-adopt`, plus new `vibe-do` and `vibe-do-group` (retaining `vibe-workflow-driver`, `openspec-to-vibesdd`, `speckit-to-vibesdd`).
   - Auto-select single open change, hide plumbing CLI flags (`chg-*`, `--with-change`, `--pin`, `--plan-only`) inside skill procedures, use `add-doc` so new spec files stay inside the change until `fold`, and update `vibe-workflow` `diagnose.rs` to inspect locked `vibesdd` `[[skill]]` entries dynamically.
3. **Eliminating "Early vs Late Apply" & CLI Semantics (`vibe-cli`):**
   - Add `vibe change fold <ID> [--plan-only]` as primary spec-folding subcommand (`apply` retained as backward-compatible CLI alias).
   - Add `--check [--with-change <ID>]` to public `vibe specmap` CLI (`crates/vibe-cli/src/commands/specmap.rs`), sharing/mirroring the open-change anchor overlay (`pending-fold`) from `xtask/src/specmap.rs`.
   - Zero-config `vibe init` + `vibe install` SDD package & skill projection onboarding across `vibesdd`, `openspec`, and `speckit` modes without breaking vanilla or minimal test fixtures.
4. **Non-Breaking Parity in `org.vibevm.sdd/vibeopenspec@1.0.16` & `org.vibevm.sdd/vibespeckit@1.0.16`:**
   - Preserve 100% of vanilla OpenSpec 2.2 and SpecKit 1.4 layouts and step-by-step `vos-*` / `vsk-*` skills.
   - Replace `vos-neon` -> `vos-do` and `vsk-neon` -> `vsk-do` (upgraded to the 2-Entry-Point + adaptive gear-shift contract), add `vos-do-group` and `vsk-do-group`, and align `vos` / `vsk` routers with the 1-screen lifecycle & campaign map.
5. **Pluggable Routing Driver Architecture & Multi-Party Protocol in `org.vibevm.sdd/bounded@1.0.16` + Campaign Lifecycle in `org.vibevm.sdd/quickplan@1.0.16`:**
   - `bounded/v1.0.16/rules/do-group.md` + `do-group.templates.md` (100% transport-neutral, scrubbed of pilot repo paths per `PROP-094`) + open driver contract `rules/routing/DRIVER-CONTRACT.md` + first-wave drivers `rules/routing/{orca,subagents}.md` + external locked-package driver resolution (`<group>/<pkg>#<path>`).
   - `quickplan/v1.0.16` human-facing campaign lifecycle skill (`steward-campaign`) wiring 1 Campaign = 1 Branch/Worktree (`vibe wt`) + branch-bound Steward context + automatic outward change-ID & commit-evidence sync.

## Out of Scope
- Modifying historical `<= 1.0.15` package directories or historical `1.0.14`/`1.0.15` trial recordings.
- Implementing `*-do-big` in this wave (the `<dialect>-do*` namespace and `quickplan` campaign seam are prepared for it).
- Public GitHub/GitVerse binary release tags without explicit owner instruction.
