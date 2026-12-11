# Acceptance

1. Running `vwt remove <parent>` when `<parent>` has living child worktrees fails with `WtError::LivingChildren` containing `"living children"`, each child's branch name (or path if detached), `--reparent` (with the surviving ancestor name), and `--recursive`, and contains zero `"failed to parse"` or `"malformed file"` text.
2. `journal::reserve_remove` without `reparent` returns the same `WtError::LivingChildren` diagnostic when living children exist.
3. `cargo test -p vibe-wt --test wtf_family_cli` and `cargo test -p vibe-cli --test cli_wt_family wtf_post_exit_retains_grandchildren_and_removes_clean_leaf` pass, alongside `cargo xtask fs-guard check` and `cargo xtask conform` on touched files.
