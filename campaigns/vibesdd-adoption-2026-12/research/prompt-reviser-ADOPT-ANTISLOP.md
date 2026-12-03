##subagent-quiet-clause

You are the **Stage G Entry Reviser** for Milestone 3 **`ADOPT-ANTISLOP`** (`PROP-095`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm` — NEVER your own worktree!)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-ANTISLOP.entries.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-ANTISLOP.skeptic.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-WORKFLOW.entries.json` (read-only check for M1 file/type names)
- All existing M3 entry files under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`
- Live baseline files in `/data/git/vibevm` to verify EVERY skeptic claim before fixing or rejecting! Do NOT read `PROP-055`.

### Broadcast Stage H Lead Decisions to Apply (See `DECISIONS.md`)
1. **Shared `fixtures/vibesdd-adoption-evals/` contract (M3 + M4):** Freeze `manifest.toml` (`schema = 1`, additive `[[cases]]` with `id`, `track = "deslop" | "mig"`, `dir`, zero hardcoded count), Rust harness as trusted binary executor writing `RUN_DIR`, and `python3 -I fixtures/vibesdd-adoption-evals/check.py <CASE_ID> <RUN_DIR>` as pure evidence-only grader (+ `--verify-manifest`).
2. **Host `ZERO-BYPASS` change directories:** Every M3 completing entry that runs a pinned host `vibe change` fold on `PROP-095` reserves its own unique bounded `vibevm/vibespecs/changes/adopt-<entry-id-lowercase>/**` path in `Write` (both `.md` and `.entries.json`).
3. **Accelerator revision honesty:** `Facility` carries `subject_revision: Option<String>` and `source_sha256: Option<String>` — report `unknown` / `None` when `discipline/health/latest.json` carries no revision; never stamp requested HEAD onto an unversioned file.
4. **Activating `slop`, `deslop`, and `upgrade`:** Authorize and serialize the prior M1 unsupported-track test file(s) (`crates/vibe-cli/tests/workflow_cli.rs` and the M1 frontier test) in the activating M3 entries, migrating ONLY the newly enabled verb/track assertion while keeping Wave 3 (`import`/`adopt`) unsupported assertions intact, and run both tests.
5. **Splitting oversized entries (`too-big`):** Split `SLOP-TRACK-D-ENGINE-4`, `TRACK-U-UPGRADE-2`, `DESLOP-EVALS-1`, and `DESLOP-EVALS-2` cleanly into bounded <= 500 authored-line entries using next free numbers of their respective groups (`SLOP-TRACK-D-ENGINE-5`, `TRACK-U-UPGRADE-3`, `DESLOP-EVALS-3`, `DESLOP-EVALS-4`, etc.), keeping each of the 7 `PROP-095` `impl/done` flips strictly on the final proving entry (with `#[specmark::spec(verifies = ...)]` edges and genuine blind cold-reader verification!).
6. **Immutable boundaries:** NEVER touch `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` or `fixtures/vibesdd-evals/**`.
7. **Apply Evidence Quorum on ALL 38 findings** in `ADOPT-ANTISLOP.skeptic.md`: every single `- [ ]` MUST become either `- [x] fixed: <what changed>` or `- [x] rejected: <reason + exact verified path::item counter-evidence>`. Fix ALL real issues (CI binary trust / PATH shadow, real DCE/DSE/DTE predicates, real `fold/effect.rs` byte-driven cohort expansion including inline facts & removed verifiers, local trusted Skeptic & witness verification with `ring` Ed25519 / local attestation, real offline `registry check-compat`, `vibe update` target-pin preflight, bounded `skill install --path --scope project --yes`, real `vibe_specdoc::convert` byte preview, real mid-migration recovery, separate blind reader envelopes + grader-only answer key).

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` and confirm ZERO M3 errors/warnings, all 7 `PROP-095` facts flipped exactly once, zero open `- [ ]` items in `ADOPT-ANTISLOP.skeptic.md`, and clean DAG. Report concise summary!
