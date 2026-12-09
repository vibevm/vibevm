##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area.

# Mode 3 Bounded Executor Packet — `UWT-02a` (`crates/vibe-cli` Core Unification & `wt exec` → `wt agent`)

- **Campaign:** `unified-wt-agent-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-02a.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
- **Branch:** `uwt/UWT-02a` (branched from Wave 1 `8654c0bef`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/main.rs`
  - `crates/vibe-cli/src/cli/agent.rs`
  - `crates/vibe-cli/src/cli/wt.rs`
  - `crates/vibe-cli/src/cli/mcp_inventory_tests.rs`
  - `crates/vibe-cli/src/commands/mod.rs`
  - `crates/vibe-cli/src/commands/agent.rs`
  - `crates/vibe-cli/src/commands/agent/**`
  - `crates/vibe-cli/src/commands/prompt/flags.rs`
  - `crates/vibe-cli/src/commands/wt/**`
  - `crates/vibe-cli/src/commands/wt_exec.rs` (DELETE)
  - `crates/vibe-cli/tests/cli_wt_exec.rs` (DELETE)
  - `crates/vibe-cli/tests/cli_wt_agent.rs` (CREATE)
  - `crates/vibe-cli/tests/cli_wt_parity.rs`
  - `crates/vibe-cli/tests/cli_agent_launch.rs`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `crates/vibe-cli/src/commands/init/mod.rs`, or any spec/doc file.

## Wave 1 APIs Already Landed in `vibe-wt` (`8654c0bef`)
- `vibe_wt::WtCommand::Agent(vibe_wt::cli::agent_forward::AgentForwardArgs)` is ALREADY defined on `vibe_wt::WtCommand` (where `AgentForwardArgs { pub args: Vec<OsString> }`).
- `vibe_wt::HostHooks` is unchanged (`exec_agent: Option<&'a dyn Fn(&Path) -> WtResult<()>>`; non-zero exit codes propagate cleanly via `Err(WtError::CommandExit(code))`).
- Therefore in `crates/vibe-cli/src/cli/wt.rs`:
  - Delete `enum WtCommand` and `struct ExecArgs` completely.
  - Set `WtArgs.command: vibe_wt::WtCommand` directly (`#[command(subcommand)]`).
- In `crates/vibe-cli/src/commands/wt/mod.rs`:
  - Intercept `vibe_wt::WtCommand::Agent(cmd)` BEFORE building `WtCli` and calling `HostHooks::run_with_ready`, run `mutation_cwd(...)` recovery-before-mutation check first, then call `agent::run(ctx, &cwd, &env, args.yes, offline, cmd.args)` returning `Result<i32>`.
  - Wire `HostHooks.exec_agent` (`picker_agent`) to call `agent::run_picker(ctx, path, &env, offline)` and map non-zero exit `Ok(code)` (`code != 0`) to `Err(WtError::CommandExit(code))`.
- In `crates/vibe-cli/src/main.rs` (`587` baseline lines — keep strictly `< 600`!):
  - Update `Command::Agent(args)` at line 366 to mirror `Command::Wt` at line 466: call `commands::agent::run(&ctx, args, composition::vvm_offline(cli.offline))` returning `Result<i32>` and return `ExitCode::from(u8::try_from(code).unwrap_or(1))` when `code != 0`. (Passing `offline` also prepares `UWT-02b`.)

## Standing Rules Binding This Task
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `uwt/UWT-02a` (e.g. `feat(vibe-cli): unify agent and worktree agent launch engine and remove wt exec`). **NEVER run `git push`.**
3. **Strict conform & fs-guard discipline:**
   - Every modified or newly created production file in `crates/vibe-cli/src/**` AND the new test file `crates/vibe-cli/tests/cli_wt_agent.rs` MUST stay **strictly `< 600` lines**. (Pre-existing `crates/vibe-cli/tests/cli_agent_launch.rs` is already > 1500 lines — make only a small focused addition there.)
   - Every new module under `crates/vibe-cli/src/**` MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT")` (or matching scope).
   - Keep `commands/agent/launch.rs` strictly `< 500` lines by extracting `paths.rs`, `launch/store_access.rs`, and `launch/process.rs`.
   - Never call `std::process::exit` inside `commands/agent/**` or `commands/wt/**`; propagate `Result<i32>` cleanly!
   - Follow `fs-guard` / `vibe-safefs` rules (zero new violations in `cargo xtask fs-guard check`).
4. **Scope boundary with `UWT-02b`:**
   - `UWT-02a` implements unified launching, `--worktree <branch|path>`, `--no-store-access`, `--use-prefix`/`--no-prefix`, `--agy-carrier`, `--dry-run` / `--dry-run --json`, `--pick-launcher`, stealth override fallback, `wt exec` deletion, and `LaunchDisposition::Replace` vs `LaunchDisposition::Wait` (`ChildOutcome { code: i32, interrupted: bool }`).
   - Do **NOT** implement `+wt` / `+wtui` / `+ask` / `+keep` / `+merge[/force]` / `+remove[/force]` or post-exit lifecycle finalization yet — that belongs to Wave 3 (`UWT-02b`). Keep the `commands/agent/launch.rs` (`launch_at(...)`) and `commands/wt/agent.rs` APIs clean and composable so `UWT-02b` can plug worktree selectors & post-exit lifecycle directly on top!
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing `needless_borrows_for_generic_args` diagnostic in untouched code. Do NOT edit `commands/init/mod.rs`. When running `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings`, verify **ZERO diagnostics in any modified or newly created file** (and report if only `commands/init/mod.rs:569` remains).

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-02a.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and newly created `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent uwt_`
4. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_agent_launch uwt_`
5. `cargo test -p vibe-cli --test cli_wt_agent --test cli_wt_parity --test cli_agent_launch`
6. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note pre-existing `commands/init/mod.rs:569` if present).
7. `cargo xtask fs-guard check` (0 stale, 0 violations)
8. `cargo xtask conform check` (0 new findings)
9. Grep check confirming zero live `wt_exec` / `WtCommand::Exec` references in `crates/vibe-cli/src/`.

If any contract ambiguity or out-of-scope blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file in `crates/vibe-cli/src/**` and `tests/cli_wt_agent.rs`, exact `launch_at` / `wt::agent` signatures exposed for `UWT-02b`, and test/gate results.

Placement: this machine (local), the user named it.
