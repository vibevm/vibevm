##subagent-quiet-clause

You are the **Stage E Decomposer** for Milestone 2 **`ADOPT-HOST-NEON`** (`PROP-094`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-ecosystem.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`
- Live baseline files in `/data/git/vibevm`:
  - `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.13/**`
  - `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.14/**`
  - `crates/vibe-cli/tests/trial_vibesdd/support.rs` and `first.rs`
  - `crates/vibe-cli/tests/vibesdd_lesson.rs` (verify exact filename/functions!)
  - `/data/git/vibevm/vibe.toml`
  - `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native/` (inspect latest version & `health`/`conform`/`BROWNFIELD-PROTOCOL` files!)

### Milestone Scope (`ADOPT-HOST-NEON`, 4 Capabilities, Target ~8–9 Atomic Entries)
Cross-milestone dependencies MUST reference ONLY Milestone 1 capability (`group`) IDs (`WF-CORE-MODEL`, `WF-PORTABLE-STORE`, `WF-FRONTIER-ENGINE`, `WF-DIAGNOSE-CLI`), NEVER guessed Milestone 1 entry IDs!
Produce entries across these exact 4 capability (`group`) IDs (entry IDs MUST be `<GROUP-ID>-1`, `<GROUP-ID>-2`, ...):
1. **`NEON-WORKING-RULES`**: Ship `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/**` with Process Neon v1.4 on-demand role pages (Mode 1 Audit / Product Freeze with explicit selection != confirmation / Mode 2 delta, steward leaf state translation `blocked`, local transport neutrality, zero unconditional boot bloat) AND fix the stale `1.0.12` boot paths verified in `working-rules/v1.0.13`. Keep `v1.0.13` untouched!
2. **`VIBESDD-1015-PACK`**:
   - **CRITICAL FIRST ENTRY (F0-005):** Pin legacy `trial_vibesdd` (and `vibesdd_lesson` if it resolves unversioned `vibesdd`) fixture resolution to `=1.0.14` BEFORE `v1.0.15` exists in the local vibepacks catalogue, keeping `v1.0.14/` and `PROP-091`/`PROP-092`'s 12 eval recordings 100% immutable!
   - **CRITICAL SEAL RULE (F0-012):** Seal ALL files of `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` COMPLETELY in this capability (`min_vibe_version = "1.0.14"`, exact `git-practices =1.0.13`, 6 skills adding `vibe-workflow-driver`, ALL five track recipes including dormant Wave 2/3 recipes gated by runtime capability check, `references/antigravity-claude-antislop.md`, and CLI bootstrap for Cursor/Antigravity/Claude Desktop) BEFORE host lock enrollment so Wave 2/3 NEVER modify `v1.0.15/` bytes! Verify `1.0.14` & `1.0.15` coexistence and old-binary/Wave-1-only capability gate (`WF-UNSUPPORTED-TRACK`).
3. **`AI-NATIVE-ACCEL`**: Implement optional `crates/vibe-workflow/src/accelerator/{mod.rs,ai_native.rs}` (zero hard dependency in core!) detecting installed `org.vibevm.ai-native/{rust-ai-native,typescript-ai-native,go-ai-native}` packages in consumer project lock/manifest and exposing structured observational adapters for `health` (`latest.json`, `danger_band_files`, `deviation_debt`), `conform`, `tripwire`, `fast-loop`, `codemod`, `tcg`, and `BROWNFIELD-PROTOCOL-v0.1`, degrading cleanly with `available: false` when absent.
4. **`HOST-WAVE1-BRIDGE`**:
   - Implement general **`Track V` (`bridge`)** workflow engine in `crates/vibe-workflow/src/tracks/bridge.rs` (separate from the host pilot!) with fold target-kind classification (`section` vs inline `<FACT fact="true">` via pinned enclosing section preserving sibling IDs and canonical write preflight where `fold-would-reformat` never silently rewrites historical files).
   - Enroll `/data/git/vibevm/vibe.toml` into mixed-version Wave 1 (`vibesdd =1.0.15`, `working-rules =1.0.14`, `[project].process = "vibesdd"`, zero blanket bump of the 47 `1.0.13` packages, zero rewrite of untouched historical `PROP-*`) and add an end-to-end host dogfood integration test exercising an existing baseline unit + new change slice, `private <-> shared` move, all 3 control levels, and `ZERO-BYPASS` enforcement (preserving ambient conform baseline 146/0 new).

### Spec Fact Coverage (All 4 `PROP-094` Facts MUST Have an Exact `impl/done` Flip Entry)
- `NEON-WORKING-RULES-1014`
- `VIBESDD-1015-SURFACE`
- `STACK-ACCELERATOR-SEAM`
- `HOST-BRIDGE-MIXED`

### Outputs
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/<ENTRY-ID>.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-HOST-NEON.entries.json`
Save as you go, verify zero open-decision words, exact `title == Outcome`, `TERM=xterm-256color` for any `vibesdd_lesson` check, and report concise summary.
