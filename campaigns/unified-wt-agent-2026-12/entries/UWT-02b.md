# UWT-02b — `+wt` / `+wtui` / `+ask` / `+keep` / `+merge[/force]` / `+remove[/force]` Grammar & Guarded Post-Exit Lifecycle

Outcome: Both `vibe agent <launcher> ...` and `vibe wt agent <launcher> ...` (and therefore `vwt agent`) support the complete `+` modifier grammar (`+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask` default, `+keep`, `+merge`, `+merge/force` -> `force_merge`, `+remove`, `+remove/force` -> `force_remove`) and symmetric long flags (`--on-exit`, `--force-merge`, `--force-remove`), with `WorktreeLease` pinned-base ownership tracking (`D2-A`), lock-holder checks BEFORE merge, and the exact frozen `D1a-1` / `D1b-1` guarded post-exit finalizer.
Write:   `crates/vibe-cli/src/commands/agent/**`, `crates/vibe-cli/src/commands/wt/**`, `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`, `crates/vibe-cli/tests/cli_agent_launch.rs`
Check:   `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe uwt_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_agent_lifecycle uwt_ && cargo test -p vibe-cli --test cli_wt_agent_lifecycle --test cli_wt_agent --test cli_agent_launch`
State:   accepted 57bce89bd, packets 1/6, failed checks 0/2
Note:    Depends on: UWT-02a. Spec: `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT`.

## Required Implementation Details (All Gate F Blockers #3–#5, #7–#8 Resolved)

1. **Conform 600-line budget:** Keep every new and modified production `src/**` file and `tests/cli_wt_agent_lifecycle.rs` strictly `< 600` lines!

2. **Unified `+` Modifier & Symmetric Flag Parser (`crates/vibe-cli/src/commands/agent/launch/worktree_mods.rs`, NEW, `< 350` lines + unit tests `uwt_`):**
   - Types:
     - `WorktreeTarget`: `Plain`, `CurrentWorktree`, `CreateAuto`, `CreateOrOpenNamed(String)`, `Existing(String)`, `Picker`.
     - `WorktreeExitStrategy`: `Ask`, `Keep`, `Merge`, `Remove`.
     - `WorktreeMods`: `target: WorktreeTarget`, `strategy: WorktreeExitStrategy`, `explicit_strategy: bool`, `force_merge: bool`, `force_remove: bool` (strictly separate booleans!).
   - Exact D3-A rules:
     - On `vibe agent`: launcher MUST be first; if first token starts with `+` (e.g. `vibe agent +wt claude`), error immediately with `"put the launcher first: vibe agent claude +wt"`.
     - Scan contiguous wrapper header before `--`: recognize exact case-sensitive `+wt`, `+wt=<name>`, `+wtui`, `+ask`, `+keep`, `+merge`, `+merge/force`, `+remove`, `+remove/force` alongside `--worktree`, `--on-exit`, `--force-merge`, `--force-remove`, `--use-prefix`, `--no-prefix`, `--agy-carrier`, `--worker-prefix`, `--no-store-access`, `--dry-run`, `--json` (when paired with `--dry-run`).
     - Bare `+wt`: peek immediate next token; consume as `<name>` iff present, nonempty, does NOT start with `-` or `+`, and `vibe_wt::is_valid_literal_branch_name(tok)` is true. Otherwise `CreateAuto` (so `+wt "fix the bug"` → `CreateAuto` + prompt `"fix the bug"`; `+wt -p hi` → `CreateAuto` + `["-p", "hi"]`; `+wt -- fix` → `CreateAuto` + `["fix"]`; `+wt +merge` → `CreateAuto` + `Merge`).
     - `+wt=<name>`: validate `is_valid_literal_branch_name(name)`, fail clearly on empty/invalid (never fall back to prompt).
     - Unknown `+...` in header (e.g. `+mrege`, `+remove/forc`, `+ask/force`) → clear usage error listing valid modifiers + `-- +...` escape hint.
     - Conflicts: reject repeated/conflicting targets (`+wt +wtui`, `--worktree a +wt`), repeated/conflicting strategies (`+merge +remove`), mismatched force (`--on-exit merge --force-remove`), both forces (`--force-merge --force-remove`), bare `--force-merge` maps to `(Merge, force_merge=true, force_remove=false)` and bare `--force-remove` maps to `(Remove, force_merge=false, force_remove=true)`, reject exit strategy without worktree target on plain `vibe agent` (`vibe agent claude +remove` → error!).
     - Delimiter ABI: plain `vibe agent` (no worktree target) preserves legacy `--` passthrough; worktree mode (`+wt`/`+wtui`/`vibe wt agent`) consumes the first `--` as the Vibe/native boundary (`-- --` forwards literal `--`).
     - Default strategy: `Ask` for `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`; `Keep` for `vibe wt agent` with `CurrentWorktree` or `--worktree <existing>` unless explicitly set!

3. **Worktree Acquisition, Hydration & `WorktreeLease` (`crates/vibe-cli/src/commands/wt/agent.rs`):**
   - Before creation/selection, capture `launch_base_branch` and `launch_base_oid` (`vibe_wt::branch_oid`) from the calling worktree!
   - Target acquisition:
     - `CreateAuto`: loop bounded attempts calling `allocate_unique_petname` + `run_switch` with `create = true, require_new_branch = true, base = Some(launch_base_branch), execute = [], no_cd = true, clobber = false` (retrying ONLY on branch-exists race, NEVER silently attaching to an existing branch!).
     - `CreateOrOpenNamed(name)`: distinguish already-checked-out worktree (`dir_created=false, branch_created=false`), existing local branch (`create = false`, `dir_created=true, branch_created=false`), and absent branch (`create = true, require_new_branch = true, base = Some(launch_base_branch)`, `dir_created=true, branch_created=true`).
     - `Picker` (`+wtui`): non-TTY refuses cleanly before creating anything! On TTY, call `vibe_wt::picker::run_picker` with `host_exec = false` (so `Ctrl-E` does NOT recursively launch); `Switch(path)` opens existing (`run_owned=false`), `Create(name)` runs `CreateOrOpenNamed(name)`, `Cancelled` / `Remove` exits cleanly without launching!
   - **Pre-launch D2-A ownership check:** Build `WorktreeLease { path, branch, launch_base_branch, launch_base_oid, dir_created, branch_created, is_primary }`, `run_owned = dir_created && branch_created && !is_primary`. If `!lease.run_owned` and explicit `Remove` (plain or `force_remove`) or explicit `Merge` with `force_merge`, **refuse BEFORE launching the agent**!
   - **Host Hydration (never `switch -x`!):** Whenever `lease.dir_created`, run `commands/wt/hydrate::hydrate(donor, &lease.path, None)` before launching the agent!
   - **Pure `--dry-run --json`:** For `CreateAuto` report `worktree_target: "create-auto"`, `target_dir: null` / `"pending"`; for `Picker` report `worktree_target: "picker"` without opening TUI; ZERO worktrees created, ZERO hydration, ZERO carrier writes!

4. **Guarded Post-Exit Finalizer (`crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs`, NEW, `< 320` lines):**
   - Run child via `LaunchDisposition::Wait` with parent cwd outside `lease.path`; restore terminal state before any interactive prompt.
   - Revalidate `lease.path` still matches registered worktree on `lease.branch` in the same repo before ANY mutation (if child switched branches or path vanished, fail closed → Keep + diagnostic!).
   - **`Ask`:** on non-TTY / `--quiet` / unattended / child non-zero or interrupted → `Keep` (print path + `vwt merge` / `vwt remove` hint, return child code). On interactive TTY after exit 0 → styled `dialoguer::Select` defaulting to **Keep**, offering **Merge** (when clean & eligible) and **Remove** (ONLY when `lease.run_owned`). Esc/Cancel → Keep.
   - **`Merge` (`D1b-1`):**
     - Requires child exit 0 and `!interrupted` (else Keep + return child code).
     - Requires `lease.run_owned` for `force_merge`; for plain `+merge` on `run_owned` (or clean eligible borrowed when chosen in `+ask`), check `vibe_wt::check_holders_clear(&lease.path, &controls)` **BEFORE** calling `run_merge`!
     - Plain `+merge`: verify pinned `launch_base_oid` still matches target ref, call `run_merge(..., MergeOptions { target: Some(launch_base_branch), rebase: false, squash: false, keep: true, .. })`.
     - `+merge/force` (`force_merge = true`, `lease.run_owned` only): if dirty or diverged from `launch_base_branch`, call `run_merge` with backed-up `squash = true`, `rebase = diverged`, `keep = true` (still refusing conflicts, target overlap, non-zero exit, and active lock holders!).
     - After successful merge: if `lease.run_owned`, revalidate & call `run_remove_guarded(..., force: false, force_delete: false, keep_branch: false, Some(RemovalControls { kill_holders: false, reap: false, wait: Duration::ZERO, strict_locks: false }))`. If post-merge removal refuses, print **merged / retained** (never claim rollback!).
   - **`Remove` (`D1a-1`):**
     - Requires `lease.run_owned` and `!interrupted`.
     - Plain `+remove`: requires child exit 0, clean working tree, AND `vibe_wt::is_branch_integrated_into_oid(&repo, &branch, &lease.launch_base_oid)? == true` **BEFORE** staging, then `run_remove_guarded(..., force: false, force_delete: false, keep_branch: false, Some(controls))`.
     - `+remove/force` (`force_remove = true`): permits unmerged commits (setting `keep_branch = true`, printing recovery branch name + OID via `branch_oid`!) AND/OR dirty/untracked via `vibe-wt`'s backup snapshot (`force = true`, `force_delete = false` — if backup fails, refuses!), AND non-zero normal exit (still refusing SIGINT, primary/borrowed, and active lock holders!).

5. **Bounded Witness Tests (prefixed `uwt_`!):**
   - Unit tests in `worktree_mods.rs` (`--bin vibe uwt_`): all 15+ D3-A parser cases (`+wt`, `+wt fix`, `+wt "fix bug"`, `+wt -p hi`, `+wt +merge`, `+wt=feat`, `+wtui`, `+merge/force`, `+remove/force`, `+wt claude` error, `+mrege` error, `--` boundary, conflicts, distinct `force_merge`/`force_remove`).
   - Integration tests in **NEW `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`** (`< 550` lines, `--test cli_wt_agent_lifecycle uwt_`):
     - `uwt_plus_wt_auto_petname_keep_and_named_worktree`
     - `uwt_plus_ask_non_tty_degrades_to_keep_without_hanging`
     - `uwt_preexisting_and_primary_refuse_remove_before_launch`
     - `uwt_plain_remove_keeps_unmerged_and_dirty_while_force_remove_retains_branch_and_backup`
     - `uwt_plain_merge_fast_forwards_and_force_merge_squashes_diverged_with_backup`
     - `uwt_nonzero_exit_keeps_on_plain_and_merge_force_while_remove_force_cleans_owned`
     - `uwt_real_binary_delimiter_and_dry_run_create_zero_worktrees`

## Explicit Constraints
- Zero edits outside `Write` area. Keep every modified/new production `src/**` file and `tests/cli_wt_agent_lifecycle.rs` strictly `< 600` lines.
- Run `rustfmt --edition 2024 --check` on all modified/new files, `cargo clippy --no-deps -p vibe-cli --tests -- -D warnings` (zero warnings in touched files), `cargo xtask fs-guard check`, `cargo xtask conform check` (0 new findings), and the FULL `Check` command before committing.
