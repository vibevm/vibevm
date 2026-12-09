# Intent — `chg-9976d776e8e7d69efdcfb867d18b72d6` (`worktree-family`)

Implement Worktree Family (Cycle A of the Vibe Tree Worktrees & Files Master Vision):
- Concurrent, versioned family store at `<git_common_dir>/vwt/family.json` + persistent `family.lock` (OS `File::try_lock` with bounded monotonic backoff, `revision` + `prev_sha256` CAS, durable `pending` intents before Git mutation, atomic temp-file/fsync/persist replacement, stable non-reused IDs `wt0..wtN` and persistent `rainbow_slot`, and idempotent self-healing reconciliation against NUL `git worktree list --porcelain -z`).
- Parent→child worktree creation (`vwt switch --child [--no-stash]`, `vibe agent +child` / `+wt --child` / `--no-stash` / `+no-stash`) with read-only 3-state dirty transfer (staged index tree + working bytes + untracked non-ignored files via no-follow Auto CoW/copy, zero writes to parent worktree/index/`refs/stash`, hydration protection manifest) vs commits-only `--no-stash`.
- Family-aware default merge target (living parent branch, never silently retargeting a child to `main`) and centralized non-leaf removal guard (`--reparent` vs safe-only postorder `--recursive` preflighting all descendants against a surviving target before any deletion).
- Agent- and `grep`-friendly single-line CLI `vwt family` / `vibe wt family` (`tree`, `parent`, `children`, `siblings`, `root`, `lineage`, `reparent`, `--plain`, `--flat`, `--format pairs|tsv|json`).

Authoritative contract: `campaigns/worktree-family-2026-12/CONTRACT.md`.
Spec anchor: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY`.
