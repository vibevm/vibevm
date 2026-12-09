##subagent-quiet-clause

# Mode 2 Gate F — Fresh Cold Entry Review (`unified-wt-agent-2026-12`)

You are an independent Fresh Cold Entry Reviewer for Process Neon Mode 2 Gate F (`neon-decompose.md` §5).
**Baseline SHA:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (plus Wave 0 `PROP-074` anchor commit checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT read `VISION.md` or `audit/` design discussions** — evaluate the plan and entries **cold** against `CONTRACT.md`, the actual codebase in your worktree, and `vibevm/vibedeps/org.vibevm.sdd.bounded/1.0.15/rules/worker.md` & `decomposing.md`!
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/gate-f-review.md`.
- Do NOT spawn subagents.

## Inputs to Review Cold
1. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/PLAN.md`
3. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-01.md` through `UWT-03.md`
4. `/data/git/vibevm/vibevm/vibespecs/changes/chg-a691bdac045ce075c07c83b68ad0de9f/{intent.md,acceptance.md,delta.toml}`
5. Verify against actual files in your worktree!

## Gate F Cold Checklist
1. **Compilation & Ordering:**
   - After `UWT-01` changes `vibe-wt` (`SwitchReport.branch_created`, `SwitchOptions.require_new_branch`, `HostHooks.exec_agent` return type if changed, `PickerOutcome`, `WtCommand::Agent`), verify whether `cargo test -p vibe-wt` and `cargo test -p vibe-wt --no-default-features` compile cleanly on their own AND note any breaking API changes `UWT-02` MUST handle in `vibe-cli`!
   - Check if `UWT-01` or `UWT-02` touches any file outside its declared `Write` area (`crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/tests/*`, `crates/vibe-wt/Cargo.toml`, etc.)!
2. **Contract Fidelity & Safety:**
   - Do all closed-vocabulary names (`+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask`, `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force`, `force_merge`, `force_remove`, `vibe wt agent`, `vwt agent`, `VIBE_VWT_DELEGATED`) match `CONTRACT.md` verbatim?
   - Are `D1a-1`, `D1b-1`, `D2-A`, `D3-A`, `D4-A` unambiguously specified so an executor doesn't have to guess?
   - Check `fs-guard`, `conform` (600-line budget!), `mcp_inventory`, and `--no-default-features` lean tests!
3. **Witness Checks:** Will every `bash tools/cargo-test-ran.sh` filter match real new tests?

## Deliverable
Write `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/gate-f-review.md` with:
- Clear **VERDICT**: `PASS` or `REVISE` (with exact numbered blockers).
- Per-entry cold audit table (`UWT-01`..`UWT-03`).
- Exact list of any missing files in `Write` areas, API traps, or spec/conform blockers.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
