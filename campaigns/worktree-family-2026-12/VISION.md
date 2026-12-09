# Phase 0 Vision — Cycle A: `worktree-family-2026-12`

- **Parent Master Vision:** [vibe-tree-worktrees-files-vision.md](/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/vibe-tree-worktrees-files-vision.md)
- **Campaign:** `worktree-family-2026-12` (Cycle A of 3: `worktree-family` → `vibe-files-and-shell` → `vibe-tree-worktrees`)
- **Base Commit:** `f2d63c885faa915a045f78c95fa60803b8e76411` (`main`, unpushed local tip after `unified-wt-agent-2026-12`)

## Goal
Introduce **Worktree Family** — a logical, Git-non-invasive parent→child hierarchy for worktrees inside `vibe-wt` and `vibe-cli`:
1. **Concurrent, versioned family store (`<git_common_dir>/vwt/family.json` + `family.lock`):**
   - Stores logical parent→child links, monotonic `revision`, SHA-256 content digest, stable short IDs (`wt0`, `wt1`, ...), creation metadata (`created_from_oid`, `transfer_mode`), and stable `rainbow_slot` (ready for Cycle B/C `vibe tree` & `vibe files` color harmony!).
   - Protected by a 3-layer concurrency protocol: OS exclusive file lock with bounded wait/backoff + optimistic `revision`/digest CAS + atomic temp-file/fsync/rename + self-healing reconciliation against `git worktree list --porcelain -z` (missing intermediate parent re-parents living children to nearest living ancestor).
2. **Parent → Child creation with safe dirty working-tree transfer (default) vs `--no-stash` (commits-only):**
   - Creating a child worktree from any existing worktree (primary OR already-child!) branches from the parent's `HEAD` and transfers staged, unstaged, and untracked non-ignored files into the child **without mutating the parent working tree, parent index, or `refs/stash`** (using a read-only temporary `GIT_INDEX_FILE` snapshot + `vibe-reflink` CoW for untracked files).
   - Passing `--no-stash` transfers commits only (clean child at `parent_HEAD`).
   - Refuses cleanly if the parent has unmerged conflict entries unless `--no-stash` is specified.
3. **Family-aware `merge` and `remove`:**
   - `vwt merge` (and `+merge`) from a child worktree defaults its merge target to the child's **living family parent branch** (unless an explicit `--target` is passed).
   - `vwt remove` on a parent worktree that still has living children refuses silent orphaning and provides explicit choices (`--reparent` to promote children to the nearest living ancestor, or `--recursive` to remove the entire subtree with full lock/dirty/integration guards!).
4. **Agent-first, `grep`-friendly CLI (`vwt family` / `vibe wt family` / `vibe worktree family`) + `+wt --child` / `+child`:**
   - Strictly **one worktree per line** with inline `key=value` tokens (`id=`, `parent=`, `depth=`, `slot=`, `state=`, `ahead=`, `locks=`, `path=`) — zero multi-line wrapping, zero path truncation, automatic `--plain` ASCII when piped (`!isatty`), plus `--flat`, `--format pairs|tsv|json`.
   - Navigation subcommands for scripts and AI agents: `tree` (default), `parent`, `children [--recursive]`, `siblings`, `root`, `lineage`, `reparent <target> --onto <parent>`.
   - Ergonomic creation on both `vwt switch -c <name> --child [--no-stash]` and unified agent launches (`vibe agent <launcher> +wt --child [--no-stash]` / `+child`).
