##subagent-quiet-clause
You are the Mode 2 Gate F Fresh Cold Entry Reviewer (read-only) for campaign `stealth-dialects-worktrees-2026-12` at pinned HEAD `a11688fd21ed545353bd4f9d51bfd32e62f8665f` in `/data/git/vibevm`.
Do NOT edit product files, do NOT run builds or tests, and do NOT commit.
Write your Gate F verdict (`PASS` or `REVISE` with numbered blockers) ONLY to `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/audit/raw/gate-f-review.md`.

Read:
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/VISION.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/entries/SDW-01.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/entries/SDW-02.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/entries/SDW-03.md`
- `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/entries/SDW-04.md`

Verify against the actual Rust sources at HEAD:
1. **Cross-crate compilation on Wave 1 (`SDW-01`):** Are there ANY missed `ProjectSection { ... }`, `SelectedWorkspace { ... }`, `SourceDescriptor`, or `render_stealth_redirect(...)` call sites or exhaustive matches outside `SDW-01`'s Allowed Write Area that would break `cargo check --workspace --all-targets`?
2. **Cross-crate compilation on Wave 2 (`SDW-02`):** Are there ANY missed `DialectSourceRead { ... }` literals, `pin_dialect` callers, or `vibe-check` callers outside `SDW-02`'s Allowed Write Area?
3. **Wave 3 disjointness (`SDW-03` vs `SDW-04`):** Do `SDW-03` and `SDW-04` have 100% disjoint Allowed Write Areas AND zero missing exhaustive CLI matches (e.g. `InitArgs`, `Command::Change`, `Command::Check`, `Command::Install`, `Command::Spec`, `Command::Where`, `Command::Coverage`, `Command::Facts`)?
4. **Line budgets (`< 600` physical lines):** Flag any file in any entry that is at risk of exceeding 599 lines (`project.rs` 595, `cli/pkg.rs` 594, `init/mod.rs` 587, `launch.rs` 598, `install/direct.rs` 578, `source_descriptor/mod.rs` 552).
5. **Security & correctness invariants:** Check `anchor = "target"` trust boundaries, `discover_selected` malformed-manifest preservation, per-worktree mirror isolation & lockfile, `STEALTH-BOOT-<key>.md` concurrency, `materialize-local` propagation, and `wt remove` cleanup.

Emit a clear `Verdict: PASS` or `Verdict: REVISE` with numbered, actionable blockers.

Placement: this machine (local), the user named it.
