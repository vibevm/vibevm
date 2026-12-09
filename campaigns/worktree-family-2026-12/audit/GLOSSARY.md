# Glossary — `worktree-family-2026-12`

- **Worktree Family:** Logical parent→child tree of Git worktrees sharing one `<git_common_dir>`, stored in `<git_common_dir>/vwt/family.json` without altering Git's internal `.git/worktrees` format.
- **Family ID (`id`):** Stable compact identifier (`wt0` for primary, `wt1`, `wt2`, ... monotonically allocated) used in `vwt family` one-line output (`id=wt2 parent=wt1`) for effortless `grep` and scripting.
- **Dirty Transfer (default on `--child`):** Read-only capture of parent's staged, unstaged, and untracked non-ignored working-tree state via a temporary `GIT_INDEX_FILE` + `vibe-reflink` copy into the new child, leaving parent working tree, parent index, and `refs/stash` completely untouched.
- **`--no-stash`:** Opt-out flag on child creation that transfers commits only (`parent_HEAD`) and skips dirty working-tree transfer.
- **Self-Healing Reconciliation:** Lazy validation of `family.json` nodes against `git worktree list --porcelain -z`: vanished leaves are pruned; vanished intermediate parents re-parent living children to their nearest living ancestor.
- **`rainbow_slot`:** Deterministic color slot (`0..7`) allocated per worktree in `family.json` so Cycles B & C (`vibe files` and `vibe tree` `Worktrees`) share exact persistent color identity without extra migration.
