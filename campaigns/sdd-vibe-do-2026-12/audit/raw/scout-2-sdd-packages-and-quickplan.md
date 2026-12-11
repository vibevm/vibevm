# Mode 1 Scout 2 Audit Report — SDD Package Family `1.0.16`, Trinity Coexistence & Quickplan Campaign Seam

- **Baseline:** `23cc5e649d8cb984c26f38eeecdb392bac09e54b` (`observed`)
- **Inventory:** 175 files, 18,071 lines across `bounded`, `working-rules`, `vibesdd`, `vibeopenspec`, `vibespeckit`, `quickplan` (`v1.0.16`).

## Key Verified Findings (`observed`)
1. **Trinity Test Target Versions:**
   - `trinity_w1_vibesdd*`, `trinity_w2_openspec.rs`, `trinity_w3_speckit.rs`, and `trinity_w0b_packs/{bounded,elevation}.rs` are **100% pinned to `=1.0.15`** (`SLOT = ".../1.0.15"`). Leaving `v1.0.15` untouched keeps all of them green.
   - `trinity_w0b_packs.rs` (`w0b_host_roles_match_locked_bounded`) and `trinity_w0b_packs/sdd.rs` (`sdd_short_aliases_resolve_all_seven_flows`) target **`1.0.16`** live.
   - `crates/vibe-workflow/src/diagnose.rs:456-463, 556` and `crates/vibe-workflow/tests/diagnose_distinguishes_consumer_domains.rs:341` inspect projected skill names and must accept dynamic manifest `[[skill]]` declarations (`1.0.15` `vibesdd-*` and `1.0.16` `vibe-*`).
2. **Strict SDD Skill Hygiene & Line Caps:**
   - `vibesdd`: `SKILL.md <= 26` lines (`vibe-inspect <= 10` lines; zero `"PASS"`, `"BLOCK"`, `"ready to merge"` verdict tokens in `vibe-inspect`, `hygiene_check.py`, `drift_check.py`). `00-flow-vibesdd.xml <= 500` tokens; `[requires.packages]` holds only `"flow:org.vibevm.world/git-practices" = "=1.0.16"`.
   - `vibeopenspec`: every `SKILL.md <= 28` lines; `transitive_markdown_links(SKILL.md) == include == projected_files`; zero `opsx` / `ops-*`.
   - `vibespeckit`: `SKILL.md <= 28` lines (`vsk-checklist <= 20`, `vsk-analyze <= 52` with 6 `"vibe "` lines); **strictly zero** `pin` / `fold` / `apply` / `close` / `coverage --change` / `vibe-change.toml` / `closure.toml` (SpecKit features live permanently in `specs/<feature>/` with no fold backend).
   - `bounded`: `rules/**` sits outside `vibevm/vibespecs/`, so `0` bytes enter `STATIC.xml`/`INDEX.md`, `0` files are parsed by `compat::inventory`, and consumer `spec_format = "xml"` copies `rules/**/*.md` verbatim (`SlotFileDisposition::Copied`). Clean-room `portable()` forbids `vcode`, `lingam`, `astra`, `fable`, `opus`, `--lang ru`, `/home/`, `/tmp/`, `/ops\b`, `m1..m10`, and duplicate single-owner `OBLIGATIONS` paragraphs.
   - `quickplan`: places `skills/` inside `vibevm/vibespecs/skills/steward-*` (using SpecDoc Markdown `<status .../>`, `{#root}`, `@fact:... @status:impl/done`), unlike `vibesdd`/`vibeopenspec`/`vibespeckit` which place `skills/` at package root!
3. **`working-rules@1.0.16` Independence:**
   - `org.vibevm.world/working-rules` and `org.vibevm.sdd/bounded` are intentionally independent (tested by `elevation.rs:157-258` and `trinity_w2_openspec.rs:1301-1381`); `working-rules/v1.0.16` needs zero edits.
4. **`quickplan@1.0.16` Multi-Campaign Branch-Binding Architecture (`steward_home.py`):**
   - One shared Steward context CANNOT serve two concurrent worktrees (`settings.toml` `goal_node`, `current_node`, and `GOAL.md` live in `~/.vibe/steward/contexts/<uuid>/`).
   - **Verified supported topology for `steward-campaign`:** Maintain a lightweight trunk portfolio context (`default = true`, `revisions = ["main"]`) PLUS one dedicated UUID context per active campaign branch (`default = false`, `revisions = ["campaign/<slug>"]`). With `>= 2` contexts (`trunk` + `1..N` campaigns), `campaign/<slug>` resolves deterministically via `rule = "revision"` (`exit 0`), `main` resolves cleanly to the trunk context (`rule = "revision"` / `"default"`, `exit 0` — avoiding both the `len(same_repository) == 1` leak and the `len(defaults) == 0` `ambiguous` `exit 2`), and `user-local-state.xml` + `test_steward_home.py` remain 100% intact!
