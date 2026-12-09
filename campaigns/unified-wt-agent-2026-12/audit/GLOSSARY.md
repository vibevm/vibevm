# Mode 1 Audit Glossary — `unified-wt-agent-2026-12`

Closed vocabulary and case-settled terms for the unified worktree agent launch engine.

| Term | Closed Values / Meaning | Settling Case / Distinction |
|---|---|---|
| `+wt` | Auto-named new worktree target modifier (petname generator in `vibe-wt`), hydrated before agent launch. | `vibe agent claude +wt` creates a brand-new worktree on a new branch with an auto-generated petname. |
| `+wt <name>` / `+wt=<name>` | Named worktree target modifier. | Opens an existing worktree for `<name>` OR creates & hydrates a new worktree/branch `<name>`. Must track `created_by_this_run: bool` so post-exit `+remove` knows whether the worktree was pre-existing! |
| `+wtui` | Interactive worktree TUI picker target modifier. | Opens `vibe-wt` picker (including an option to create a new worktree) and launches the agent in the selected worktree. |
| `WorktreeExitStrategy` | Closed enum: `Ask` (default) \| `Keep` \| `Merge` \| `Remove`. | Governed by `+ask` (default), `+keep`, `+merge`, `+remove`, and `--on-exit ask\|keep\|merge\|remove`. On non-TTY / unattended / `--quiet`, `Ask` degrades safely to `Keep`. |
| `force_merge` | Distinct `bool` field (default `false`), set by `+merge/force` or `--force-merge`. | Separate from `force_remove`! Authorizes force behavior on merge only, never implies `force_remove`. |
| `force_remove` | Distinct `bool` field (default `false`), set by `+remove/force` or `--force-remove`. | Separate from `force_merge`! Authorizes force removal (`--force`, dirty/unmerged override) on remove only, never implies `force_merge`. |
| `vibe wt agent` / `vwt agent` | Unified worktree agent launch subcommand, **replacing** `vibe wt exec` (which is deleted). | Runs the exact same unified launch engine as `vibe agent` (named launchers + full `PROP-076` + `use_prefix` + `vibedeps` store access + stealth override + `--dry-run`). |
