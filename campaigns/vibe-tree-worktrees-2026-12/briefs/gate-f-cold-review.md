##subagent-quiet-clause

# Mode 2 Gate F — Cold Entry Review for Cycle C (`vibe-tree-worktrees-2026-12`)

You are a **read-only** Gate F cold reviewer for Cycle C (`vibe-tree-worktrees-2026-12`) pinned at `ba17eab3f60741dcac4631da0853fc7143792301`. Do NOT edit any product files, do NOT run `cargo build`/`cargo test`, and do NOT commit anything. Write your verdict (`PASS` or `REVISE` with numbered blockers) ONLY to:
`/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/raw/gate-f-review.md`

## Files to Read
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/PLAN.md`
3. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/audit/TRIAGE.md`
4. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-01.md`
5. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-02.md`
6. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-03.md`
7. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-04.md`
8. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-05.md`
9. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-06.md`
10. Spot-check the actual pinned Rust call sites in `crates/vibe-cli/src/commands/` for every struct/enum/function that `WTW-01`..`WTW-05` modify (`WorktreePrefs`, `ProbeOwner`/prober callers, `FileManagerWidget`, `DirMeta`, `PendingAction`, `SearchOutcome`, `Category`, `Target`, `from_contrib`, `WorktreeMods`, `repos/data.rs`, `contrib/input.rs`, `wt/agent.rs`, `prefs/tui/settings.rs`, `prefs/tui/form/**`) to verify **100% green compilation at every single wave boundary**!

## Gate F Audit Criteria
1. **Per-wave compilation completeness:** Does every wave (`WTW-01`..`WTW-05`) include ALL callers/exhaustive matches/struct literals/Prefs form definitions that would break compilation when that wave changes a type or signature? (Especially check: `WorktreePrefs` literals in tests or `settings.rs` / `ui_prefs.rs` / `prefs/tui/form/**`; `DirMeta` literals in `dir_meta_cache.rs` / `vfs3_tests.rs` / `file_manager/tests.rs`; `Update` / `submit` callers in `workspace_tui`; `Category`/`Target`/`SearchOutcome` callers in `search_everywhere_tests.rs` / `search_render_tests.rs`; `from_contrib` callers; `WorktreeMods` callers in `request.rs` / `preview.rs`!)
2. **Contract & Triage coverage:** Does every `CRITICAL`, `HIGH`, and `MEDIUM` item (`C1`–`C4`, `H1`–`H9`, `M1`–`M6`) have an explicit wave owner and concrete witness?
3. **Line-budget realism:** Are any files in `WTW-01`..`WTW-05` dangerously close to 600 lines (or 450 lines in `worktrees/**`) without an extraction plan?
4. **Gate honesty:** Do all `Check:` commands use real binaries/test targets that exist at `ba17eab3f` (or are created by that wave)?

Give a crisp `Verdict: PASS` or `Verdict: REVISE` with exact numbered blockers (`file:line` cited) so the coordinator can fix them cleanly before Wave 1 dispatch.

Placement: this machine (local), the user named it.
