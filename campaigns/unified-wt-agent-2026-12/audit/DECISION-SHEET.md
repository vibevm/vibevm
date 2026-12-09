# Mode 1 Decision Sheet — `unified-wt-agent-2026-12`

Date: 2026-12-09
Baseline SHA: `23e1176df003f5ab66e1ed2837c8894677b892d4` (`main`)
Status: **Ready for Owner Product Freeze → `CONTRACT.md` → VibeSDD Change & Mode 2 Decompose**

Already settled by the owner (2026-12-09):
- Unified launch engine across `vibe agent`, `vibe wt agent` / `vibe worktree agent`, `vwt agent`, and `Ctrl-E` picker; **delete `vibe wt exec` immediately**.
- `+` modifiers: `+wt` (auto petname), `+wt <name>` / `+wt=<name>`, `+wtui` (picker), `+ask` (default interactive menu), `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force` with distinct internal `force_merge: bool` and `force_remove: bool`.
- Never silently delete dirty/unmerged work; non-TTY `+ask` degrades safely to `+keep`.

Four remaining design forks to freeze before Mode 2:

---

## D1 — Exact Meaning of `force_remove` (`+remove/force`) and `force_merge` (`+merge/force`)

In ALL options, **never** remove the primary/main worktree, **never** bypass active lock-holder checks (`kill_holders = false`), and **never** force through unresolved Git merge conflicts.

### D1a — `force_remove` (`+remove/force` / `--force-remove`)
| Option | Behavior on a run-created worktree |
|---|---|
| **D1a-1 (Advice — Practical)** | Plain `+remove`: refuses if dirty/untracked OR unmerged into launch base OR non-zero agent exit. `+remove/force`: removes a **run-created** worktree even if unmerged (retaining the recovery branch ref and printing its OID!) OR dirty/untracked (creating `vibe-wt`'s snapshot backup ref `refs/vwt-backup/...` first — if backup fails, refuses!), AND even if the agent exited non-zero (still refuses on SIGINT/primary/borrowed/active lock holder!). |
| **D1a-2 (Stricter — Cold Skeptic)** | `+remove/force` waives branch integration only (removes clean unmerged directory while retaining the branch), and STILL refuses dirty/untracked trees (never runs `git add -A` backup snapshot) and non-zero exits. |

### D1b — `force_merge` (`+merge/force` / `--force-merge`)
| Option | Behavior on a run-created worktree |
|---|---|
| **D1b-1 (Advice — Practical)** | Plain `+merge`: requires exit 0, clean source, and clean fast-forward into launch base (then guarded remove of run-owned directory). `+merge/force`: permits `vibe-wt`'s backed-up rebase/squash (`refs/vwt-backup/...` created first) when the branch diverged from base or has uncommitted changes (still refuses merge conflicts, non-zero exit, dirty target overlap, and active lock holders!). |
| **D1b-2 (Stricter — Cold Skeptic)** | `+merge/force` never auto-squashes or rebases; it keeps clean fast-forward mandatory and only waives interactive merge confirmation. |

---

## D2 — Ownership & Cleanup of Pre-Existing Worktrees (`+wt <existing>` or `+wtui`)

`vibe-wt`'s `SwitchReport.created` tracks directory creation only, not branch creation. We will track `run_owned = (dir_created && branch_created)` separately.

| Option | Behavior when the selected worktree or branch already existed before this launch |
|---|---|
| **D2-A (Advice — Recommended)** | Protect pre-existing/borrowed worktrees: `+ask` defaults to **Keep** (offering Merge if clean & committed, without silently deleting a pre-existing worktree); explicit `+remove` / `+remove/force` on a pre-existing or primary worktree **refuses before launch** with a clear explanation (so `+wt main +remove/force` or `+wt existing-feat +remove` can never wipe prior work). |
| **D2-B** | Allow `+remove` / `+merge` on any linked non-primary worktree (even if pre-existing) as long as clean & integrated, refusing only primary/default worktrees. |

---

## D3 — `+` Modifier Parsing & `--` Delimiter Rule

| Option | Rule |
|---|---|
| **D3-A (Advice — Recommended)** | 1) Launcher is always first (`vibe agent <launcher> ...`; `vibe agent +wt claude` prints a helpful error `put the launcher first: vibe agent claude +wt`). 2) `+` modifiers are parsed in the contiguous wrapper header before `--`; unknown `+foo` (e.g. `+mrege`) in that header is rejected with hint to escape via `-- +foo`. 3) Bare `+wt` consumes the immediately following token as `<name>` iff it is a valid single-word branch-safe name (doesn't start with `-`/`+`, no whitespace); `+wt "fix the bug"` → auto petname + prompt `"fix the bug"`; `+wt -- fix` → auto petname + prompt `fix`; `+wt=<name>` always explicit. 4) Plain `vibe agent claude` keeps legacy `--` passthrough; worktree mode (`+wt`/`+wtui`/`vibe wt agent`/`vwt agent`) consumes the first `--` as the Vibe/native boundary (`-- --` passes literal `--`). |

---

## D4 — Symmetry on `vibe wt agent` / `vwt agent`

| Option | Rule |
|---|---|
| **D4-A (Advice — Recommended)** | `vibe wt agent <launcher>` (alias `vibe worktree agent`) and standalone `vwt agent <launcher>` (delegating via sibling `vibe[.exe]` with `VIBE_VWT_DELEGATED=1` loop guard and zero Cargo dependency on `vibe-cli`, plus standalone `Ctrl-E` picker!) accept **BOTH** the `+` shorthands (`+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask`, `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force`) **AND** the long flags (`--worktree <branch|path>`, `--on-exit ask\|keep\|merge\|remove`, `--force-merge`, `--force-remove`, `--use-prefix`, `--no-prefix`, `--agy-carrier <hook\|agent>`, `--no-store-access`, `--dry-run`, `--json`). Default target when neither `--worktree` nor `+wt`/`+wtui` is given: current registered worktree (`+keep`). |
