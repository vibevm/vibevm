# UWT-01 — `vibe-wt` Lifecycle Helpers, Single Shared `WtCommand::Agent` & Standalone `vwt agent` / `Ctrl-E` Sibling Delegation

Outcome: `vibe-wt` provides a non-Jinja petname allocator, `SwitchReport.branch_created` + `SwitchOptions.require_new_branch`, pinned-OID branch integration & OID helpers, one literal branch-name predicate, one shared `WtCommand::Agent` leaf (preserving host `vibe-cli` compilation via `cargo check -p vibe-cli --bin vibe`), and standalone `vwt agent` + `Ctrl-E` sibling `vibe[.exe]` delegation using `WtEnv` (zero new ambient env reads, zero `vibe-cli` dependency, green under both default and `--no-default-features`).
Write:   `crates/vibe-wt/src/**`, `crates/vibe-wt/tests/**`
Check:   `bash tools/cargo-test-ran.sh -p vibe-wt --lib uwt_ && bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib uwt_ && bash tools/cargo-test-ran.sh -p vibe-wt --test uwt_agent_forward uwt_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe`
State:   accepted 8654c0bef, packets 1/6, failed checks 0/2
Note:    Depends on: UWT-00 (`07beca9a1`). Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT`.

## Required Implementation Details (All Gate F Blockers #1–#4, #7–#8 Resolved)

1. **Conform compliance (strict `< 600` lines per file, module scopes, doctests, NO new ambient `std::env::var` reads!):**
   - Put new code in focused modules (`crates/vibe-wt/src/petname.rs` and `crates/vibe-wt/src/cli/agent_forward.rs`) with `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT")` and compiling doc examples on public items.
   - Use `crates/vibe-wt/src/env.rs` (`WtEnv`) for `PATH` and `VIBE_VWT_DELEGATED` (NEVER introduce new `std::env::var` calls in `cli/agent_forward.rs` — conform's `ambient-env` rule!).
   - Keep `crates/vibe-wt/Cargo.toml` untouched (`sha2`, word files, `tempfile` are already unconditional!).

2. **Host API compatibility at Wave 1 boundary (Gate F #1 & #2):**
   - **KEEP `HostHooks.exec_agent` signature as `Fn(&Path) -> WtResult<()>`** (do NOT break `vibe-cli/src/commands/wt/mod.rs`!). Propagate non-zero child exit codes via existing `WtError::CommandExit(code)` (`cli/dispatch.rs:105–109` already maps `WtError::CommandExit(code)` directly to exit code `code`!).
   - **KEEP `PickerOutcome` enum variants intact** (`Switch`, `Create`, `Remove`, `ExecAgent`, `Cancelled`) so host callers stay green; update only the stale user-facing hint in `picker/model.rs:144` & `picker/render.rs:160` & `cli/dispatch/selection.rs:101` from `vibe wt exec --help` to `vibe wt agent --help`!
   - **Single shared `WtCommand::Agent` leaf (Gate F #2):** Add ONE `Agent(AgentForwardArgs)` variant to `vibe_wt::cli::WtCommand` (where `AgentForwardArgs { #[arg(trailing_var_arg = true, allow_hyphen_values = true)] pub args: Vec<OsString> }`). Because `vibe-cli/src/cli/wt.rs` flattens `WtCommand`, this defines `wt agent` ONCE for both `vwt` and `vibe wt`! In `vibe-wt`'s `dispatch.rs`, `WtCommand::Agent` calls the sibling forwarder (when running standalone without a host `agent` callback, OR via an optional `HostHooks.run_agent` hook that `vibe-cli` plugs in during `UWT-02a`!). Add `pub run_agent: Option<&'a dyn Fn(&[OsString]) -> WtResult<()>>` (default `None` in `HostHooks::default()` so `vibe-cli` compiles unchanged at Wave 1!).

3. **Non-Jinja Petname Allocator & Literal Branch Predicate (`crates/vibe-wt/src/petname.rs`):**
   - Reuse `include_str!("template/words/adjectives.txt")` and `include_str!("template/words/nouns.txt")` unconditionally (works under `--no-default-features`!).
   - `pub fn generate_petname(seed: &str, attempt: u32) -> String` (SHA-256 over seed + attempt → `<adjective>-<noun>`).
   - `pub fn allocate_unique_petname(repo: &RepoContext, existing_worktrees: &[WorktreeInfo], max_attempts: u32) -> WtResult<String>`: checks `refs/heads/<name>` AND `existing_worktrees` branch names, retrying up to `max_attempts`.
   - `pub fn is_valid_literal_branch_name(name: &str) -> bool` (Gate F #3): nonempty, no whitespace or ASCII control chars, does NOT start with `-` or `+`, not `@`, no leading/trailing `/`, no `//`, no `..`, no `@{`, no `~`/`^`/`:`/`?`/`*`/`[`/`\`, no component starting with `.` or ending with `.` or `.lock`. Accepts valid single-word Git refs like `feature-a`, `feat/login`, `name@host`, `café`.

4. **Ownership Tracking & Collision-Safe Fresh Create (`crates/vibe-wt/src/ops_switch.rs`, `ops_switch/review.rs`):**
   - Add `pub require_new_branch: bool` (default `false`) to `SwitchOptions` and `pub branch_created: bool` (default `false`) to `SwitchReport` (update `ops_switch.rs` doctests & `cli/dispatch.rs` literals).
   - When `opts.require_new_branch` is `true`: reject any already-existing local branch BEFORE mkdir/clobber AND invoke `git worktree add -b <branch>` so a concurrent branch race fails cleanly with a distinct error instead of silently attaching!
   - Populate `branch_created = true` ONLY when `git worktree add -b` created a brand-new branch (`created = true, branch_created = false` when creating a new directory for an already-existing branch!).

5. **Pinned-OID Integration & Branch OID Helpers (`crates/vibe-wt/src/git/integration.rs`, re-exported from `lib.rs`):**
   - `pub fn branch_oid(repo: &RepoContext, branch: &str) -> WtResult<String>` (`git rev-parse --verify refs/heads/<branch>`).
   - `pub fn is_branch_integrated_into_oid(repo: &RepoContext, branch: &str, target_oid: &str) -> WtResult<bool>` (`git merge-base --is-ancestor refs/heads/<branch> <target_oid>` — pure read-only pre-staging check against the **pinned launch base OID**, immune to ref drift!).
   - Also expose `pub fn is_branch_integrated_into(repo: &RepoContext, branch: &str, target_branch: &str) -> WtResult<bool>` calling `branch_oid` + `is_branch_integrated_into_oid`.
   - Also expose `pub fn check_holders_clear(worktree: &Path, controls: &RemovalControls) -> WtResult<()>` (or re-export `lock_guard::clear_with_consent` cleanly from `lib.rs`) so `vibe-cli` can check active lock holders **BEFORE** running `run_merge`!

6. **Standalone `vwt agent` & `Ctrl-E` Sibling Delegation (`crates/vibe-wt/src/cli/agent_forward.rs`, `main.rs`, `env.rs`):**
   - Add `pub vwt_delegated: bool` (read from `VIBE_VWT_DELEGATED == "1"`) to `WtEnv::from_process()` in `env.rs` (zero ambient reads in `agent_forward.rs`!).
   - In `main.rs`, before Clap parses `WtCli`, detect `vwt [global wt flags: -C/--chdir <dir>, --config <path>, -y/--yes, --quiet, --plain, --no-color] agent <raw OsString tail...>` (preserving ALL trailing `OsString` tokens including `--`, `--model`, `+wt`, `+merge/force`, spaces, and Unix non-UTF-8 byte-for-byte!).
   - Forward global wt flags **after `wt`** as `vibe wt [forwarded global wt flags] agent <raw OsString tail...>` (Gate F #2: `-C`/`--config`/`-y` are `WtArgs` flags, NOT root `vibe` flags!).
   - Sibling lookup: check `std::env::current_exe()?.with_file_name(if cfg!(windows) { "vibe.exe" } else { "vibe" })` first; if absent, search `env.path` entries skipping empty/relative entries (NEVER searching cwd/repo!), rejecting same-file-as-self!
   - Recursion guard: if `env.vwt_delegated`, refuse immediately with clear recursion error; otherwise spawn with `.env("VIBE_VWT_DELEGATED", "1")`, inherited stdio, wait, and relay exact exit code (via `WtError::CommandExit(code)` on non-zero).
   - Wire standalone `main.rs` `HostHooks { exec_agent: Some(&|path| forward_ctrl_e(path, ...)), ..Default::default() }` to invoke sibling `vibe wt agent --pick-launcher --worktree <path>` and propagate exit code!

7. **Bounded Witness Tests (prefixed `uwt_`!):**
   - Library unit tests (`--lib uwt_`, compiling under BOTH default AND `--no-default-features`!):
     - `uwt_petname_generates_valid_branch_without_jinja`
     - `uwt_literal_branch_validator_handles_valid_and_invalid_names`
     - `uwt_switch_tracks_branch_created_separately_and_enforces_require_new_branch`
     - `uwt_pinned_oid_integration_checks_ancestor_without_staging`
   - Integration test file `crates/vibe-wt/tests/uwt_agent_forward.rs` (`--test uwt_agent_forward uwt_`, using `CARGO_BIN_EXE_vwt`!):
     - `uwt_vwt_agent_forwards_raw_argv_and_global_flags_after_wt` (verifies `vwt -C <dir> agent claude +wt +merge/force -- --json 'two words'` invokes fake sibling `vibe` with exact `["wt", "-C", <dir>, "agent", "claude", "+wt", "+merge/force", "--", "--json", "two words"]` and relays nonzero exit code 37!)
     - `uwt_vwt_agent_refuses_delegation_loop_and_missing_sibling`
     - `uwt_vwt_agent_ignores_relative_cwd_vibe_on_path`
   - Update `crates/vibe-wt/tests/standalone_dispatch.rs` if any assertion checks the old `vibe wt exec --help` string.

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified/new file strictly `< 600` lines.
- MUST verify `cargo check -p vibe-cli --bin vibe` passes at Wave 1 boundary!
- Run `cargo fmt -p vibe-wt -- --check`, `cargo clippy --no-deps -p vibe-wt --tests -- -D warnings`, `cargo clippy --no-deps -p vibe-wt --no-default-features --tests -- -D warnings`, `cargo xtask fs-guard check`, `cargo xtask conform check`, and the FULL `Check` command before committing.
