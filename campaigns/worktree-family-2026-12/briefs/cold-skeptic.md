##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the crates you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 adversarial audit!

# Mode 1 Cold Skeptic — Adversarial Audit of Worktree Family Hazards & Edge Cases

- **Campaign:** `worktree-family-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/cold-skeptic.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/BASELINE.md`

## Adversarial Attack Surface (Rank Every Finding by Severity: Critical / High / Medium)
Inspect `crates/vibe-wt/src/**` and `crates/vibe-cli/src/commands/{agent/launch,wt}/**` and attack EVERY weak seam in the proposed Worktree Family design:
1. **Concurrency & Crash Recovery on `family.json`:**
   - Two agents call `vwt switch -c --child` or `vwt remove` at the exact same millisecond. What can corrupt `family.json`? What if a process is `SIGKILL`ed mid-write or mid-`git worktree add` (directory created in Git, crash before `family.json` updated, OR `family.json` updated before `git worktree add` fails)?
   - What if `family.lock` is held by a dead process vs live slow process? How do Linux `flock` and Windows `LockFileEx` behave across crashed holders vs stale lockfiles?
   - Path canonicalization & Windows `\\?\` verbatim prefixes, symlinks in worktree paths, case-insensitive filesystems (macOS APFS / Windows NTFS) — how should `family.json` match paths against `git worktree list --porcelain -z` so nodes never duplicate or vanish?
2. **Dirty Working-Tree Transfer Hazards (Parent → Child):**
   - Attack the temporary `GIT_INDEX_FILE` + `git apply` + `vibe-reflink` untracked transfer plan:
     - Unmerged conflict entries (stage 1/2/3 in parent index) — what happens?
     - Symlinks pointing outside the repo (or relative symlinks) in untracked or modified files — security/traversal hazard (`vibe-safefs` / `fs-guard`)!
     - Binary files, CRLF / `core.autocrlf`, `.gitattributes` filters / LFS, deleted files, mode-only (`+x`) changes, submodules (`160000` gitlinks), nested git repos inside untracked dirs!
     - Partially staged files (same file modified in BOTH index AND worktree — `MM` in `git status`)!
     - What if transfer fails halfway through? Should the newly created child worktree be rolled back cleanly or marked partial?
     - Race condition if the user/agent edits a file in the parent *during* transfer — guarantee ZERO mutation to parent and clear detection/reporting!
3. **Graph Invariants, Cycles & Lifecycle Hazards:**
   - `reparent A --onto B` when `B` is a descendant of `A` → cycle (`A -> B -> A`)!
   - Removing a parent with living children (`--reparent` vs `--recursive`): what if a descendant has active lock holders, dirty files, or unmerged commits? What if `--recursive` deletes child 1 and fails on child 2?
   - Merging a child whose parent branch is currently checked out in the parent worktree: remember Git refuses `git update-ref` / `git fetch .` or ff-merging into a branch checked out in ANOTHER worktree unless handled cleanly! Check how `crates/vibe-wt/src/ops_merge.rs` ALREADY handles merging into a checked-out target worktree (does it work when target is a linked parent worktree, not just primary?)!
   - `WorktreeLease` in `vibe-cli`: if `vibe agent claude +wt --child +remove` runs and transfers parent's dirty changes into the child, then the agent makes NO commits and exits 0 — the child is STILL dirty from inherited parent changes! Verify `D1a-1` plain `+remove` refuses to wipe inherited dirty changes silently!
4. **Agent/Grep CLI Parsing Hazards:**
   - Branch names with spaces? (Impossible in Git, but paths CAN have spaces, quotes, newlines, or `=`!). How should `path=` be formatted in `tree` / `pairs` / `tsv` / `json` so `grep` works cleanly AND paths with spaces don't break `pairs`?
   - `conform.toml` / `fs-guard` / `< 600`-line file budgets in `vibe-wt` (`cli/mod.rs` is already 524 lines, `cli/dispatch.rs` 494, `ops_switch.rs` 538, `ops_merge.rs` ~500, `ops_remove.rs` ~480!).

## Output Format
Write a sharp, ranked, line-cited Markdown report to `/data/git/vibevm/campaigns/worktree-family-2026-12/audit/raw/cold-skeptic.md`. Every Critical/High finding MUST include a concrete mitigation. When finished, call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
