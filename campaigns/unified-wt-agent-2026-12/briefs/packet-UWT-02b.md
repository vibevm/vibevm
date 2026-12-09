##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area.

# Mode 3 Bounded Executor Packet — `UWT-02b` (`+wt` / `+wtui` / `+ask` / `+keep` / `+merge[/force]` / `+remove[/force]` Grammar & Guarded Post-Exit Lifecycle)

- **Campaign:** `unified-wt-agent-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-02b.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
- **Branch:** `uwt/UWT-02b` (branched from Wave 2 `85dd4d8ac`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-cli/src/commands/agent/**`
  - `crates/vibe-cli/src/commands/wt/**`
  - `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs` (CREATE)
  - `crates/vibe-cli/tests/cli_agent_launch.rs`
- **Zero edits outside your Write Area!** Do NOT edit `crates/vibe-wt/**`, `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/commands/init/mod.rs`, or any spec/doc file.

## Wave 1 & Wave 2 APIs Already Landed on `main` (`85dd4d8ac`)
- In `vibe-wt`:
  - `vibe_wt::{allocate_unique_petname, generate_petname, is_valid_literal_branch_name}`
  - `vibe_wt::{branch_oid, is_branch_integrated_into_oid, is_branch_integrated_into, clear_with_consent}`
  - `vibe_wt::ops_switch::{SwitchOptions { require_new_branch, .. }, SwitchReport { created, branch_created, .. }, run_switch, run_switch_with_options}`
  - `vibe_wt::ops_merge::{MergeOptions, MergeReport, run_merge}`
  - `vibe_wt::ops_remove::{RemoveOptions, RemovalControls, run_remove, run_remove_guarded}`
  - `vibe_wt::picker::run_picker`
- In `vibe-cli` (from `UWT-02a`):
  - `commands/agent/launch.rs` (`462` lines): `run(ctx, argv, offline) -> Result<i32>`, `launch_at(ctx, target_dir, source_root, source_kind, request, disposition) -> Result<ChildOutcome>`
  - `commands/agent/launch/request.rs` (`76` lines): `Request::parse(argv, hosted)`
  - `commands/agent/launch/preview.rs` (`79` lines): `Preview::emit(...)`
  - `commands/agent/launch/process.rs` (`110` lines): `LaunchDisposition::{Replace, Wait}`, `ChildOutcome { code, interrupted }`
  - `commands/wt/agent.rs` (`126` lines): `run(ctx, cwd, env, yes, offline, args) -> Result<i32>`, `run_picker(...)`, `launch_request(...)`
  - `commands/wt/hydrate.rs`: `hydrate(source: Option<&Path>, dest: &Path, mode)` (run host hydration whenever `lease.dir_created`, NEVER `switch -x`!)

## Standing Rules Binding This Task
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `uwt/UWT-02b` (e.g. `feat(vibe-cli): add +wt modifiers and guarded worktree agent lifecycle`). **NEVER run `git push`.**
3. **Strict conform & fs-guard discipline:**
   - Every modified or newly created production file in `crates/vibe-cli/src/**` AND the new test file `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs` MUST stay **strictly `< 600` lines**. (Pre-existing `crates/vibe-cli/tests/cli_agent_launch.rs` is already > 1500 lines — make only focused additions there if needed.)
   - Every new module (`commands/agent/launch/worktree_mods.rs`, `commands/agent/launch/worktree_exit.rs`, or helper modules) MUST carry `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT")`.
   - Never call `std::process::exit`; return `Result<i32>` cleanly!
   - Follow `fs-guard` / `vibe-safefs` rules (zero new violations in `cargo xtask fs-guard check`).
4. **Critical Safety & Parser Invariants (MUST MATCH `CONTRACT.md` & `entries/UWT-02b.md` EXACTLY):**
   - `force_merge: bool` and `force_remove: bool` MUST be two distinct booleans (`+merge/force` sets ONLY `force_merge`, `+remove/force` sets ONLY `force_remove`; mismatched or combined forces error!).
   - Plain `vibe agent` (no worktree target) MUST keep legacy `--` passthrough unchanged (`cli_agent_launch.rs` existing tests MUST remain green!). Worktree mode (`+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `vibe wt agent`) consumes the first `--` as the Vibe/native boundary.
   - `run_owned = dir_created && branch_created && !is_primary`. Pre-launch refusal BEFORE spawning the agent if `!run_owned` and explicit `Remove` (plain or `force_remove`) or explicit `Merge` with `force_merge`.
   - Pin BOTH `launch_base_branch` AND `launch_base_oid` (`vibe_wt::branch_oid`) BEFORE launch.
   - Check active lock holders (`vibe_wt::clear_with_consent` with non-killing `RemovalControls`) BEFORE `run_merge` as well as during `run_remove_guarded`.
   - Plain `+remove`: check `is_branch_integrated_into_oid(&repo, &branch, &launch_base_oid)` BEFORE staging!
   - `+remove/force`: retain branch (`keep_branch = true`) when unmerged commits exist and print recovery branch + OID (`branch_oid`); use `vibe-wt`'s backup snapshot (`force = true`, `force_delete = false`) for dirty/untracked; still refuse SIGINT, primary/borrowed, and active lock holders!
   - Pure `--dry-run` / `--dry-run --json` for `+wt`, `+wt <name>`, `+wtui`: NEVER create worktrees, NEVER open TUI, NEVER hydrate, NEVER write carriers!
5. **Known pre-existing Clippy exception in `vibe-cli`:**
   - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing diagnostic in untouched code. Do NOT touch `commands/init/mod.rs`; verify **ZERO diagnostics in any modified/new file**.

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-wt-agent-2026-12/entries/UWT-02b.md`

## Verification Gates (ALL MUST PASS BEFORE COMMIT)
1. `rustfmt --edition 2024 --check` on ALL modified and newly created `.rs` files.
2. `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe uwt_`
3. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent_lifecycle uwt_`
4. `cargo test -p vibe-cli --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_wt_parity --test cli_agent_launch`
5. `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero diagnostics in any modified/new file; note pre-existing `commands/init/mod.rs:569` if present).
6. `cargo xtask fs-guard check` (0 stale, 0 violations)
7. `cargo xtask conform check` (0 new findings)

If any contract ambiguity or out-of-scope blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file in `crates/vibe-cli/src/**` and `tests/cli_wt_agent_lifecycle.rs`, and test/gate results.

Placement: this machine (local), the user named it.
