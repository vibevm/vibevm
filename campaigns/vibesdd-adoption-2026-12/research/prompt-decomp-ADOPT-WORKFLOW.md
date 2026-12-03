##subagent-quiet-clause

You are the **Stage E Decomposer** for Milestone 1 **`ADOPT-WORKFLOW`** (`PROP-093`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-kernel.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- Live baseline files in `/data/git/vibevm` that your entries touch (`Cargo.toml`, `conform.toml`, `crates/vibe-cli/src/cli/command.rs`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-safefs/src/lib.rs`, `crates/vibe-requirements/src/change/`, etc.) — verify exact item names, signatures, and `wc -l`!

### Milestone Scope (`ADOPT-WORKFLOW`, 4 Capabilities, Target ~9–10 Atomic Entries)
Produce entries across these exact 4 capability (`group`) IDs (entry IDs MUST be `<GROUP-ID>-1`, `<GROUP-ID>-2`, ...):
1. **`WF-CORE-MODEL`**: Workspace-registered `crates/vibe-workflow` (`Cargo.toml`, `conform.toml`, `vibe-safefs` + `specmark` allowed, NEVER depending on `vibe-cli`/`vibe-mcp`), closed enums (`ControlLevel`, `GateClass`, `AutoControlMode`, `StepOutcome`, `StorageKind`, `WorkflowTrack`, `CandidateDisposition`, `OptimizationPass`, `SpecSmellKind`, `WorkflowErrorCode` including `WF-UNSUPPORTED-TRACK`, `WF-PREREQUISITE-MISSING`, `WF-MISSING-SELECTION`, `WF-PROMPT-NOT-FOUND`), `StepPrompt`, and `vibevm/workflow.toml` (`schema = 1`, `deny_unknown_fields`, `control_level`, `allow_yolo_override`, `auto_control`, `ratchet_baseline`) parser + precedence rules.
2. **`WF-PORTABLE-STORE`**: Publishable-by-construction portable session store (`private` `.vibe/workflows/<id>/`, `shared` `vibevm/workflows/<id>/` strictly OUTSIDE `vibevm/vibespecs/`, `custom` classified by Git exposure), held-root safe I/O (`vibe-safefs`), symlink/escape/secret publishability preflight on ALL publishable writes (including initial `start --storage shared` and post-`move`), immutable `effect_manifest.json` + detached `receipt.json`, atomic `commit.json` (monotonic generation + `last_request_sha256` + `last_response`), and crash-safe staged `move` (`private <-> shared`, zero local-root-grant leakage).
3. **`WF-FRONTIER-ENGINE`**: Idempotent `start`/`next`/`decide` frontier engine deriving post-change frontier from `process_status` + typed `change review` + observed tests, bounded `REPAIR` loop (`max_retries = 3`, `failure_fingerprint`, `halted-repeat`), 3-level `ControlLevel` (`strict` | `yolo-arch-guard` [default] | `yolo`) with honest provenance (`human-confirmed` | `auto-routine` | `auto-yolo`), out-of-band human confirmation trust boundary (`--confirm-digest`, `VIBE_AGENT_RELAY=1` refusal, `allow_yolo_override=false`, imported receipt verification pausing in `awaiting-owner`), `AutoYolo` never fabricating missing domain selections (`WF-MISSING-SELECTION`), observed-violation reporting on out-of-area external edits.
4. **`WF-DIAGNOSE-CLI`**: Consumer-root & per-domain `diagnose` (`L0a..L7` decision table from `DESIGN.md` §1.10, `mixed: true`, `unknown`, distinguishing published vs installed vs selected) and CLI-first `vibe workflow start|status|next|decide|move|diagnose` (single `Command::Workflow(WorkflowArgs)` variant in `command.rs`, single arm in `main.rs`, single row in `command_progress.rs`, frozen exit-code/refusal table where `next`/`status` returns `awaiting-owner` exit `0` vs invalid `decide`/advance returning non-zero `WF-APPROVAL-REQUIRED` with zero state mutation, plus `WF-UNSUPPORTED-TRACK` for not-yet-implemented Wave 2/3 tracks).

### Spec Fact Coverage (All 7 `PROP-093` Facts MUST Have an Exact `impl/done` Flip Entry)
Assign `Status: <FACT> becomes impl/done in this entry` (with `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` in `Write` and an exact edit step) for EVERY ONE of:
- `WF-CRATE-LAYERING`
- `WF-PORTABLE-STATE`
- `WF-IDEMPOTENT-FRONTIER`
- `WF-CONTROL-LEVELS`
- `WF-DIGEST-APPROVAL`
- `WF-CONSUMER-DIAGNOSE`
- `WF-CLI-SURFACE` (Note: `slop` subcommand wiring is added in Milestone 3; state clearly what `WF-CLI-SURFACE` delivers here or mark `WF-CLI-SURFACE` flip on the CLI entry covering the core 6 verbs + `slop` capability stub returning `WF-UNSUPPORTED-TRACK` until M3 wires telemetry — make it explicit and consistent!)

### Outputs
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/<ENTRY-ID>.md` (one per entry)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-WORKFLOW.entries.json`
Save each file as you go, double-check zero open-decision words, exact `title == Outcome`, shared-file serialization lines, and report concise summary when done.
