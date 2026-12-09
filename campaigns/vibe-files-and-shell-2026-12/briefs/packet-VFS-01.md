##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this packet and the source/test files inside your Write area (plus read-only inspection of `crates/vibe-wt/src/family/lock.rs` for existing platform no-follow open flags).

# Mode 3 Bounded Executor Packet — `VFS-01` (Bounded `FamilyStore::read()`, `+simple` Picker Escalation & `vwt` Mode Forwarding)

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Entry:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-01.md`
- **Frozen Contract:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
- **Branch:** `vfs/VFS-01` (branched from `bc11eb04c`)
- **Write Area (EXCLUSIVE):**
  - `crates/vibe-wt/src/family/store.rs`
  - `crates/vibe-wt/src/picker/**`
  - `crates/vibe-wt/src/cli/mod.rs`
  - `crates/vibe-wt/src/cli/dispatch.rs`
  - `crates/vibe-wt/src/cli/dispatch/selection.rs`
  - `crates/vibe-wt/src/cli/agent_forward.rs`
  - `crates/vibe-wt/src/main.rs`
  - `crates/vibe-wt/tests/standalone_dispatch.rs`
  - `crates/vibe-wt/tests/vfs_picker_and_store.rs` (NEW integration suite)
  - `crates/vibe-cli/src/commands/wt/mod.rs` (ONLY adding `open_full: None` to the `HostHooks` struct literal!)
  - `crates/vibe-cli/src/commands/wt/agent.rs` (ONLY confirming/handling `PickerOutcome::OpenFull` cleanly if needed!)
- **Zero edits outside your Write Area!** Do NOT edit `Cargo.toml` or any other file in `crates/vibe-cli/**`.

## Standing Rules & Gate F Invariants
1. **No AI attribution:** Never add `Co-authored-by`, `Co-authored-with`, or any AI/tool mention in commits, code, or comments.
2. **Conventional Commit, unpushed:** Make ONE clean, atomic Conventional Commit on branch `vfs/VFS-01` (e.g. `feat(vibe-wt): bound family reads and add simple picker full-mode escalation`). **NEVER run `git push`.**
3. **Strict `< 600`-line budget, `#![deny(unsafe_code)]`, zero new deps:**
   - Every modified and new `.rs` file MUST stay **strictly `< 600` lines** after formatting!
   - Zero `unsafe`, zero new Cargo dependencies, zero ambient `std::env::var` reads outside `crates/vibe-wt/src/env.rs`.
   - Zero triple backticks or `use clap::Parser` in clap doc comments so `mcp_inventory_worktree_help_has_no_rustdoc_even_on_hidden_leaves` stays green!
4. **Key Technical Requirements:**
   - `family/store.rs`: open `family.json` with OS no-follow at open (`O_NOFOLLOW` Unix / `FILE_FLAG_OPEN_REPARSE_POINT` Windows, matching `family/lock.rs`), verify opened `file.metadata()?.is_file()` (rejecting symlinks/reparse points/FIFOs/dirs!), cap reads at `1_048_576 + 1` bytes via `File::take` WITHOUT creating or locking `family.lock`, AND reject serialized writes `> 1_048_576` bytes before persist!
   - `picker/{mod.rs,model.rs,render.rs}`: add `PickerOutcome::OpenFull(PathBuf)` triggered in `Nav` ONLY (never stealing `Query`/`Name` typing or `Confirm`, ignoring `Repeat`/`Release`!) on `f`/`F`/`а`/`А`, `(CONTROL|SHIFT, z|Z|я|Я)`, CSI-u `(CONTROL, Z|Я)`, `(ALT, z|Z|я|Я)` (incl. `ALT|SHIFT` uppercase), or `F11`. Empty selection shows a status hint. Inside `cfg(feature = "tui")`, optionally push Kitty enhancement flags on stderr after alt-screen entry and pop once on exit/unwind before leaving alt-screen.
   - `HostHooks.open_full: Option<&'a dyn Fn(&Path) -> WtResult<()>>`: update `HostHooks::default()`, `crates/vibe-wt/tests/standalone_dispatch.rs:179-184`, and `crates/vibe-cli/src/commands/wt/mod.rs` (`open_full: None`). Invoke AFTER `run_picker` drops its terminal guard — zero switch, zero `cd`, zero hooks, zero hydration!
   - Standalone `vwt`: wire `open_full` to sibling `vibe wt -C <selected> +full` (with `VIBE_VWT_DELEGATED` loop guard and actionable error on missing sibling); forward `vwt [global flags] (+full|+zen|--default-mode <m>)` to sibling `vibe wt ...`; let `vwt +simple` run local picker directly without requiring sibling!

## Required Reading (Read These First)
1. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/entries/VFS-01.md`

## Verification Gates (ALL MUST EXIT 0 BEFORE COMMIT)
1. `cargo fmt -p vibe-wt -- --check` and `rustfmt --edition 2024 --check crates/vibe-cli/src/commands/wt/mod.rs crates/vibe-cli/src/commands/wt/agent.rs`
2. `bash tools/cargo-test-ran.sh -p vibe-wt --lib vfs1_`
3. `bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib vfs1_`
4. `bash tools/cargo-test-ran.sh -p vibe-wt --test vfs_picker_and_store vfs1_`
5. `cargo test -p vibe-wt`
6. `cargo test -p vibe-wt --no-default-features`
7. `cargo check -p vibe-cli --bin vibe`
8. `cargo clippy --no-deps -p vibe-wt --tests -- -D warnings`
9. `cargo clippy --no-deps -p vibe-wt --no-default-features --tests -- -D warnings`
10. `cargo xtask fs-guard check`
11. `cargo xtask conform check`

If any ambiguity or blocker arises, STOP and ask via `orca orchestration ask` before committing.

## Completion Report
When all 11 gates pass and your single commit is clean (`git status --short` empty, nothing pushed), call `worker_done` summarizing: commit SHA, exact line counts of every modified/new file, and gate counts.

Placement: this machine (local), the user named it.
