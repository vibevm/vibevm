##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area.

# Mode 3 Bounded Executor Packet — `UWT-01` (`crates/vibe-wt`)

- **Campaign:** `unified-wt-agent-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-01.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
- **Branch:** `uwt/UWT-01` (branched from `07beca9a1`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-wt/src/**`
  - `crates/vibe-wt/tests/**`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/Cargo.toml`, `crates/vibe-cli/**`, or any other crate or spec file.

## Standing Rules Binding This Task
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `uwt/UWT-01` (e.g. `feat(vibe-wt): add unified worktree agent helpers and vwt sibling delegation`). **NEVER run `git push`.**
3. **Strict conform discipline (`conform.toml` & `fs-guard`):**
   - Every modified or newly created file in `crates/vibe-wt/src/**` MUST stay **strictly `< 600` lines**.
   - Every new module in `crates/vibe-wt/src/**` MUST have `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT")` and compiling doc examples on public items.
   - **NO new ambient `std::env::var` reads** in `crates/vibe-wt/src/cli/agent_forward.rs` or any other module outside `crates/vibe-wt/src/env.rs` (`conform` enforces `ambient-env`!). Add `pub vwt_delegated: bool` to `WtEnv::from_process()` in `crates/vibe-wt/src/env.rs` instead, and pass `&WtEnv` into the forwarder.
   - Follow `vibe-safefs` / `fs-guard` rules (no raw `std::fs` calls that trip `cargo xtask fs-guard check`).
4. **Host Compatibility at Wave 1 Boundary (CRITICAL):**
   - **KEEP `HostHooks.exec_agent` signature as `Option<&'a dyn Fn(&Path) -> WtResult<()>>`** so `crates/vibe-cli/src/commands/wt/mod.rs` compiles unchanged at Wave 1!
   - **KEEP `PickerOutcome` enum variants intact** (`Switch`, `Create`, `Remove`, `ExecAgent`, `Cancelled`). Only update stale user-facing hints (`vibe wt exec --help` → `vibe wt agent --help`).
   - Add `pub run_agent: Option<&'a dyn Fn(&[OsString]) -> WtResult<()>>` to `HostHooks` with `Default` setting it to `None`.
   - Define `WtCommand::Agent(AgentForwardArgs)` ONCE in `crates/vibe-wt/src/cli/mod.rs` (since `vibe-cli` flattens `WtCommand`).
   - Note on `vibe-cli` compilation: check if `crates/vibe-cli/src/commands/wt/mod.rs` matches on `WtCommand` exhaustively — inspect it read-only before deciding whether `WtCommand::Agent` is handled cleanly in `vibe-wt`'s `dispatch.rs` without breaking `vibe-cli`! Remember: you MUST run `cargo check -p vibe-cli --bin vibe` and it MUST exit 0 without touching `crates/vibe-cli/**`!

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-01.md`
3. Read-only inspection of `crates/vibe-cli/src/cli/wt.rs` and `crates/vibe-cli/src/commands/wt/mod.rs` (only to confirm `WtCommand` / `HostHooks` compatibility — do NOT edit them!).

## Verification Gates (ALL MUST EXIT 0 BEFORE COMMIT)
1. `cargo fmt -p vibe-wt -- --check`
2. `bash tools/cargo-test-ran.sh -p vibe-wt --lib uwt_`
3. `bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib uwt_`
4. `bash tools/cargo-test-ran.sh -p vibe-wt --test uwt_agent_forward uwt_`
5. `cargo test -p vibe-wt`
6. `cargo test -p vibe-wt --no-default-features`
7. `cargo check -p vibe-cli --bin vibe`
8. `cargo clippy --no-deps -p vibe-wt --tests -- -D warnings`
9. `cargo clippy --no-deps -p vibe-wt --no-default-features --tests -- -D warnings`
10. `cargo xtask fs-guard check`
11. `cargo xtask conform check`

If any gate fails outside your Write Area or reveals a contract ambiguity, STOP and ask the coordinator via `orca orchestration ask` before committing.

## Completion Report
When all 11 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file in `crates/vibe-wt/src/**`, and test/gate results.

Placement: this machine (local), the user named it.
