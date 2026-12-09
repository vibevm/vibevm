##subagent-quiet-clause

# Mode 1 Read-Only Cold Skeptic — Data Loss, Process/TTY Lifecycle, Parsing Ambiguities & `exec` Removal

You are an independent read-only Cold Skeptic for Process Neon Mode 1 Audit of campaign `unified-wt-agent-2026-12`.
**Baseline SHA:** `23e1176df003f5ab66e1ed2837c8894677b892d4` (already checked out in your worktree).

## Strict Rules
- **DO NOT edit any product code, Cargo files, tests, or specs.**
- **DO NOT run git commit, git push, or modify any tracked files.**
- **Write ONLY ONE file:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/cold-skeptic.md`.
- Tag EVERY claim as `observed` (with exact `file:line`), `assumed`, or `unknown`.
- Do NOT spawn subagents.

## Your Adversarial Mission

Try to break the proposed unified worktree agent engine + `+wt`/`+wt <name>`/`+wtui`/`+ask`/`+keep`/`+merge`/`+merge/force`/`+remove`/`+remove/force` + `vibe wt agent` / `vwt agent` design from the perspective of data safety, terminal/signal correctness, parser ambiguity, and breaking changes.

Investigate these specific failure modes:

1. **Data Loss & Destructive Cleanup Traps (`+remove`, `+remove/force`, `+merge`, `+merge/force`):**
   - **Pre-existing worktree trap:** User runs `vibe agent claude +wt main +remove/force` or `vibe agent claude +wt existing-feature +remove` or picks an existing worktree via `+wtui +remove`! Can `+remove` or `+remove/force` EVER delete the primary/main worktree? What about a pre-existing worktree that already had commits before this agent run vs one freshly created by `+wt`?
   - **Non-zero agent exit / crash / SIGINT trap:** Agent crashes with exit code 1 or user hits Ctrl-C mid-session with `+merge` or `+remove`! What MUST happen under plain `+merge`/`+remove` vs `+merge/force`/`+remove/force`?
   - **Dirty tree / untracked files / active lock holder trap:** User forgot an uncommitted file or a background cargo build is still holding a lock in the worktree (`vibe-wt` lock guard!). Trace what happens on `+remove`, `+remove/force`, `+merge`, `+merge/force`!
   - **Silent auto-commit hazard on `+merge/force`:** Does `force_merge` ever silently commit untracked secrets/artifacts, or what SHOULD `force_merge` mean cleanly and safely?

2. **Process & Terminal Lifecycle (`execvp` vs `spawn+wait`):**
   - Inspect `crates/vibe-cli/src/commands/agent/launch.rs:486-543` (`exec()`).
   - Today on Unix, `vibe agent` replaces itself via `CommandExt::exec()`. When post-exit lifecycle (`+ask` / `+merge` / `+remove` / `+keep` summary) is active, `vibe` MUST `spawn` and `wait` instead of `execvp`!
   - Check EVERY TTY/signal trap when `vibe` stays as parent of an interactive TUI agent (`claude`, `codex`, `agy`, `opencode`, `pi`, `hermes`):
     - `SIGINT` (`Ctrl-C`) delivery when user presses Ctrl-C inside the agent TUI (parent `vibe` must NOT die before child finishes or before restoring terminal / printing worktree path!).
     - Terminal raw mode / cursor / alternate screen teardown when agent exits before showing the `+ask` interactive `dialoguer` menu!
     - Returning the agent's exit code vs cleanup exit code!
     - Non-TTY / piped stdin / `--quiet` / CI / `--dry-run` / `--json` with `+ask` (MUST NEVER hang reading stdin; degrade cleanly to `+keep`!).
     - What about `vibe agent` WITHOUT `+wt` (plain launch)? Should it keep `CommandExt::exec()` on Unix so zero overhead/signal change for ordinary launches?

3. **Parser Ambiguity & Shell Traps (`+wt <name>`, `+remove/force`, `+merge/force`):**
   - Test every tricky invocation mentally and against `clap` + `vibe agent`'s external subcommand parser (`crates/vibe-cli/src/cli/agent.rs`, `cli/wt.rs`, `commands/agent/launch/prefix_flags.rs`):
     - `vibe agent claude +wt "fix the login bug"` → `"fix the login bug"` has spaces! Must NOT become a branch name!
     - `vibe agent claude +wt fix` → is `fix` a branch name or a 1-word prompt? Document the exact unambiguous rule (`+wt <name>` vs `+wt -- <prompt>` vs `+wt=<name>`)!
     - `vibe agent +wt claude` vs `vibe agent claude +wt` — what happens if user puts `+wt` before `<launcher>`?
     - `vibe wt agent claude +wt` vs `vibe wt agent --worktree feat claude` — how does `clap` parse `+wt` / `+remove/force` alongside `--worktree` / `--on-exit` / `--force-merge` / `--force-remove` without `clap` treating `+wt` as a positional `<agent>` or unknown arg?!
     - `vwt agent claude +wt +merge/force` → forwarding all args verbatim to sibling `vibe wt agent` without `vwt`'s clap swallowing `--model` or `--no-prefix` or `--`!
     - Unknown `+foo` token (e.g. typo `+mrege` or `+remove/forc`): reject loudly before `--` or pass through? What if a real agent arg starts with `+`?

4. **Impact of Immediate `vibe wt exec` Removal:**
   - Check every test, doc, spec (`PROP-074`, `PROP-076`), MCP inventory test, picker callback (`wt/mod.rs`), and external script/workflow in the repo that currently invokes `vibe wt exec` or `vibe worktree exec` so removal is 100% clean with zero broken references!

## Deliverable Format
Write `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/audit/raw/cold-skeptic.md` with:
1. Ranked risks & failure modes (`CRITICAL` / `HIGH` / `MED` / `LOW`) with concrete attack/failure scenarios, baseline `file:line` evidence, and required mitigations.
2. Exact recommended safety matrix for `+ask`, `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force` across (clean exit 0, dirty tree, non-zero exit, pre-existing worktree, main worktree, non-TTY).
3. Exact parser disambiguation rules for `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+*/force`, `--` delimiter, and `vwt agent` forwarding.

When done, report concise summary via `worker_done`.
Placement: this machine (local), the user named it.
