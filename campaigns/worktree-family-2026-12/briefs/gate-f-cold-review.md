##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the Rust source files needed to verify write-area boundaries and compilation seams. Make ZERO edits to product/source files!

# Mode 2 Gate F — Cold Review of Cycle A (`worktree-family-2026-12`) Plan & Entries

- **Write ONLY this report:** `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/gate-f-review.md`
- **Read these files:**
  1. `/data/git/vibevm/campaigns/worktree-family-2026-12/CONTRACT.md`
  2. `/data/git/vibevm/campaigns/worktree-family-2026-12/PLAN.md`
  3. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-01.md`
  4. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02a.md`
  5. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-02b.md`
  6. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-03.md`
  7. `/data/git/vibevm/campaigns/worktree-family-2026-12/entries/WTF-04.md`

## Review Criteria (Give Verdict: `PASS` or `REVISE` with Numbered Blockers)
1. **Wave-by-wave green compilation:** Verify that at the end of EVERY wave (`WTF-01`, `WTF-02a`, `WTF-02b`, `WTF-03`), BOTH `vibe-wt` (default AND `--no-default-features`) AND `vibe-cli` (`cargo check -p vibe-cli --bin vibe`) compile cleanly without requiring edits from a later wave! (Check especially `SwitchOptions`, `SwitchReport`, `MergeOptions`, `RemoveOptions`, `WtCommand` struct literals and match arms in `crates/vibe-cli/src/commands/wt/**` and `crates/vibe-cli/src/commands/agent/launch/**`!)
2. **Exact Write Area completeness:** Check whether any entry modifies a type or enum that forces a hidden caller outside its Write Area to change (e.g., `ops_switch/history.rs`, `ops_inspect.rs`, `ops_remove/prune.rs`, `ops_merge.rs`, `vibe-cli/src/commands/wt/agent.rs`, `vibe-cli/src/commands/agent/launch/worktree_exit.rs`).
3. **Strict `< 600`-line & `conform` / `fs-guard` safety:** Verify that adding fields/hooks to `ops_switch.rs` (538), `ops_merge.rs` (556), `ops_remove.rs` (531), `cli/mod.rs` (524), `cli/dispatch.rs` (494) has an explicit extraction/delegation plan so NO file exceeds 599 lines.
4. **Contract & witness completeness:** Verify every Critical/High finding from `CONTRACT.md` (F1–F5) maps to a concrete implementation step AND a concrete `wtf_` witness test.

Write a concise, evidence-backed report with clear **VERDICT: PASS** or **VERDICT: REVISE** + numbered actionable blockers. Call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
