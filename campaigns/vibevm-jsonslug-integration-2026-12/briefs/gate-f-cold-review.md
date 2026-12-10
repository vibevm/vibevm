##subagent-quiet-clause

# Gate F Cold Review — Cycle D2 (`vibevm-jsonslug-integration-2026-12`)

- **Campaign:** `vibevm-jsonslug-integration-2026-12`
- **Pinned Revision:** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Mode:** Strictly read-only cold plan review. Do NOT modify any repository files, do NOT run builds or tests, and do NOT commit.
- **Output Path (ONLY file you may write):** `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/gate-f-review.md`

## Files to Review
1. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/PLAN.md`
3. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/TRIAGE.md`
4. `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/entries/D2-01.md` through `D2-06.md`
5. Pinned Rust call sites referenced by those entries (read-only spot checks across `crates/jsonslug/src/**`, `crates/vibe-wt/src/**`, `crates/vibe-cli/src/**`, `crates/vibe-cli/tests/**`) to catch ANY compile break, missing exhaustive match arm, write-area omission, broken test fixture, line-cap overflow (`>= 600`), or unresolved Critical/High finding!

## Required Gate F Audit Checks

Check every entry `D2-01`..`D2-06` and `PLAN.md`/`CONTRACT.md` for:
1. **Wave-by-wave green compilation:** Will every wave compile cleanly on its own (including `--all-targets`, `--no-default-features` for `vibe-wt`, and `vibe-cli` callers of `vibe-wt` after `D2-02` and `D2-03`)? Specifically check whether adding `WtCommand::Syncdb` in `D2-03` breaks any exhaustive `match` in `crates/vibe-wt/src/**` or `crates/vibe-cli/src/**` (e.g., `cli/mod.rs`, `cli/dispatch.rs`, `cli/dispatch/commands.rs`, `recover/mod.rs`, `commands/wt/mod.rs`, `cli/agent_forward.rs`)!
2. **Parallel Wave 3 (`D2-03` vs `D2-04`) disjointness:** Verify their write areas have ZERO file overlap and neither depends on code introduced by the other.
3. **Existing test fixture breakage after `D2-02` / `D2-03`:** Check `crates/vibe-wt/tests/wtf_family_store.rs`, `wtf_dirty_transfer.rs`, `wtf_family_cli.rs`, `crates/vibe-cli/tests/cli_wt_family.rs`, `crates/vibe-cli/src/commands/workspace_tui/dir_prober/tests.rs`, `worktrees/tests_embedded.rs`, `worktrees/tests_actions.rs`, `vfs3_tests.rs` — do ANY existing tests assert hardcoded `<common>/vwt/family.json` paths, exact byte-for-byte legacy `family.json` writes, or zero `vwt/` creation on `vwt list` / `vwt switch -c` that would fail in Wave 2 or Wave 3 unless accounted for in that wave's Write Area?
4. **Line-budget headroom (`< 600`):** Check current `wc -l` of every file in every entry's Write Area (`ops_remove.rs` 542, `cli/mod.rs` 543, `cli/dispatch.rs` 518, `ops_switch.rs` 486, `shell.rs` 458, `search_everywhere.rs` 445, `mod.rs` 432, etc.) and flag any file likely to exceed 599 lines without explicit extraction!
5. **`crates/jsonslug` independence & `conform.toml` / `fs-guard`:** Confirm zero `vibe-*` deps in `jsonslug`, zero ambient `std::env::var` violations, and exact non-pipefail-safe gate commands.
6. **Completeness vs Mode 1 Critical/High findings:** Confirm C1–C4 and H1–H10 from `TRIAGE.md` are genuinely closed by concrete code + witnesses (or call out any remaining blocker cleanly!).

Emit a clear verdict (`GO` or `REVISE` with numbered concrete blockers and exact fixes) to `/data/git/vibevm/campaigns/vibevm-jsonslug-integration-2026-12/audit/raw/gate-f-review.md`, then finish with a concise summary.

Placement: this machine (local), the user named it.
