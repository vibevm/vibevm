##subagent-quiet-clause

You are the **Stage G Entry Reviser** for Milestone 2 **`ADOPT-HOST-NEON`** (`PROP-094`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm` — NEVER your own worktree!)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-094-host-adoption-neon-and-accelerators.xml`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-HOST-NEON.entries.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-HOST-NEON.skeptic.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-WORKFLOW.entries.json` (read-only check for M1 updated frontier/refusal names!)
- All existing M2 entry files under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`
- Live baseline files in `/data/git/vibevm` to verify EVERY skeptic claim before fixing or rejecting! Do NOT read `PROP-055`.

### Broadcast Stage H Lead Decisions to Apply (See `DECISIONS.md`)
1. **Legacy 1.0.14 exact pinning (`VIBESDD-1015-PACK-1`):** Add `vibesdd_package/support.rs` and `vibesdd_bootstrap_collision.rs` to `Write`, pin `@=1.0.14` across all full-catalogue legacy sites, chain two explicit `cargo-test-ran.sh` invocations with `&&` (plus `TERM=xterm-256color` explicitly set on `doc check --examples` in `vibesdd_support/lesson.rs`), and run the actual legacy targets + read-only corpus check in `PACK-2` AFTER the `1.0.15` slot exists! Also test an XML-format consumer alongside the mixed fixture in `PACK-2`, fix the table count wording (7 tables including `[[process]]`), and fix `PACK-3` capability gate matrix + literal CLI bootstrap snippet!
2. **Accelerator revision honesty & split (`AI-NATIVE-ACCEL`):** Split `AI-NATIVE-ACCEL-1` into 2 bounded atoms (`AI-NATIVE-ACCEL-1` for availability/closure + `AI-NATIVE-ACCEL-2` for rooted `vibe-safefs::Project` intake, SARIF/tripwire adapters, `subject_revision: Option<String>` + `source_sha256: Option<String>` honesty, and `STACK-ACCELERATOR-SEAM` flip strictly on `AI-NATIVE-ACCEL-2`!).
3. **Host enrollment boundary (NO executor writes to `CLAUDE.md`/`AGENTS.md`/`GEMINI.md`/`vibedeps/`/`specmap.json`!):**
   - Remove `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, and `vibedeps/` from ALL executor `Write` lists (both `.md` and `.entries.json`)!
   - Keep `NEON-WORKING-RULES-1` and `NEON-WORKING-RULES-2` untouched (both verified clean!).
   - Split `HOST-WAVE1-BRIDGE-1` (general pre-enrollment + enrollment frontier aligned with M1's `WF-FRONTIER-ENGINE` vs pinned-fold/non-paragraph-unit/typed-Git-diff protection using `WorkflowRefusal::OutsideWriteArea`) and split `HOST-WAVE1-BRIDGE-3` (reusable control/move/replay harness + reusable Wave 1 lock+source identity verifier vs final real pinned host operation + fresh SARIF fingerprint/status comparison against the 146 baseline + `HOST-BRIDGE-MIXED` flip strictly on the final atom, clearly noting the Lead-owned `vibe install` / mirror-parity / `specmap` integration gate!).
4. **Apply Evidence Quorum on ALL 24 findings** in `ADOPT-HOST-NEON.skeptic.md`: every `- [ ]` MUST become `- [x] fixed: ...` or `- [x] rejected: <reason + exact verified path::item>`.

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` and confirm ZERO M2 errors/warnings (zero forbidden writes to `CLAUDE.md`/`AGENTS.md`/`GEMINI.md`, all 4 `PROP-094` facts flipped exactly once, exact `title == Outcome`, clean DAG), and zero open `- [ ]` items in `ADOPT-HOST-NEON.skeptic.md`. Report concise summary!
