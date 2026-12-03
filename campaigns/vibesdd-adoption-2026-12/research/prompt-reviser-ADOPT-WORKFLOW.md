##subagent-quiet-clause

You are the **Stage G Entry Reviser** for Milestone 1 **`ADOPT-WORKFLOW`** (`PROP-093`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm` — NEVER your own worktree!)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-WORKFLOW.entries.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-WORKFLOW.skeptic.md`
- All existing M1 entry files under `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/`
- Live baseline files in `/data/git/vibevm` to verify EVERY skeptic claim before fixing or rejecting! Do NOT read `PROP-055`.

### Broadcast Stage H Lead Decisions to Apply (See `DECISIONS.md`)
1. **Zero premature fact flips (`done-too-early`):** Remove the premature `Status: WF-CRATE-LAYERING becomes impl/done` and `Status: WF-CLI-SURFACE becomes impl/done` flips from M1 (Milestone 4's completing `MCP-WORKFLOW-PROMPTS` entry will own those two flips once `vibe-mcp` + all 7 verbs + parity land). Keep the other 5 `PROP-093` flips (`WF-PORTABLE-STATE`, `WF-IDEMPOTENT-FRONTIER`, `WF-CONTROL-LEVELS`, `WF-DIGEST-APPROVAL`, `WF-CONSUMER-DIAGNOSE`) strictly on the EXACT final M1 entry that makes ALL of each fact true — with `#[specmark::spec(verifies = ...)]` edges on the proving tests!
2. **Offline-testable production human-decision verifier:** Use workspace-locked **`ring = "0.17"`** (`Ed25519` — already in `/data/git/vibevm/Cargo.toml` and `Cargo.lock`! Zero external `gpgv`, zero `/etc` dependency!), reading pinned signer public keys from `~/.vibe/trust/workflow-signers.toml` via a testable `TrustStore` adapter (with crate-internal constructor for offline known-answer/tamper tests — NEVER exposing a caller CLI flag to override the trust anchor).
3. **Imported receipts:** Absent valid local Ed25519 trust-store verification against the exact `effect_manifest_sha256` and current HEAD, imported `auto-routine`, `auto-yolo`, and `human-confirmed` receipts pause cleanly in `awaiting-owner` (never self-corroborating from portable TOML).
4. **Splitting oversized entries (`too-big`):** Split `WF-PORTABLE-STORE-3`, `WF-FRONTIER-ENGINE-3`, and `WF-DIAGNOSE-CLI-2` cleanly into focused <= 500-line entries using next free numbers of their respective groups (`WF-PORTABLE-STORE-4`, `WF-FRONTIER-ENGINE-4`, `WF-DIAGNOSE-CLI-3`, etc.), updating `depends_on`, `order`, and `ADOPT-WORKFLOW.entries.json`!
5. **Apply Evidence Quorum on ALL 31 findings** in `ADOPT-WORKFLOW.skeptic.md`: every single `- [ ]` MUST become either `- [x] fixed: <what changed>` or `- [x] rejected: <reason + exact verified path::item counter-evidence>`. Ensure `command_progress/inventory.rs`, `cli/grouped_help.rs` `display_order`, `command_progress` policy, typed refusal details, `Cargo.lock` & overlapping-file serialization footers, and exact `title == Outcome` are 100% consistent!

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` (ignoring M2's `HOST-WAVE1-BRIDGE-2` and expecting only the 2 intentionally deferred M4 flips `WF-CRATE-LAYERING`/`WF-CLI-SURFACE` until M4 reviser adds them) and verify zero M1 errors, zero open `- [ ]` items in `ADOPT-WORKFLOW.skeptic.md`, and clean DAG. Report concise summary!
