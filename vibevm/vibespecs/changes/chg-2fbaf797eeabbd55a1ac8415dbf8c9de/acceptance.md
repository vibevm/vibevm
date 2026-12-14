# Acceptance — `vwt-panels-2026-12` (`chg-2fbaf797eeabbd55a1ac8415dbf8c9de`)

1. **Standalone Crate Boundary:** `crates/vibe-wt` (`vwt`) introduces zero heavy VibeVM workspace dependencies and preserves CLI/JSON compatibility alongside additive schema/output extensions.
2. **Seven Mandatory Safety Invariants (§6.1 of `CONTRACT.md`) After Every Mutation and After `op -> vwt undo`:**
   - (1) Zero reachable commit loss (every prior commit reachable from live refs or `refs/vwt/backup/*`);
   - (2) Uncommitted staged, unstaged, and untracked non-ignored work preserved byte-for-byte in its place or private `<git_common_dir>/vwt/shelves/<shelf_id>/` (never leaking untracked secrets into shared Git objects);
   - (3) Place-owned ignored files and build caches remain intact with zero dangling symlinks;
   - (4) `family.json` (`schema = 2`) satisfies single place parent, acyclicity, at most one active home per branch, reachable fork anchors, and exact agreement between open places and `git worktree list`;
   - (5) Slot numbers remain unique and active leases, resources, sleep state, and lifetimes are preserved;
   - (6) `git fsck` is clean and `vwt doctor` reports zero new leaks;
   - (7) Working trees match an independent reference oracle, and every `accumulate` rewrite passes the pre-commit trial-merge tree byte-identity check (`D-1`) across graph families `A`, `A-late-revert`, `B`, `C`, and `D`.
3. **Wave-by-Wave Delivery & Designer Visual Signoff:**
   - Each of Waves 1–6 closes its §6 test matrix (including failure/crash injection and `vwt undo`), passes `cargo test` (`vibe-wt`, `vibe-cli`, `vibe-reflink`), `cargo xtask conform check` (`0` new findings, `< 600` lines per `.rs` file), `cargo xtask fs-guard check`, `vibe --offline check`, and `vibe specmap --check --with-change chg-2fbaf797eeabbd55a1ac8415dbf8c9de`, and receives `vibevm-designer` signoff on `WAVE-N-FOR-DESIGNER.md` and `~/temp/vibeworktree/captures/` terminal snapshots.
4. **Header & Extension Seam Stability:**
   - Line 1 of the header performs `0` disk/Git syscalls per render frame; Line 2 exposes the 4 themed blocks (`Projects`, `Worktrees`, `Packages`, `Settings`) across `Tier::T0..T3` with `Settings` bound strictly to plain `0` (no `Shift+0`), leaving stable tab numbers and core interfaces ready for `vwt-git-client-2026-12`, `vwt-editor-bookmarks-2026-12`, `vwt-projects-2026-12`, and `vwt-header-coords-2026-12`.
