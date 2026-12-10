# Entry SDW-03 — `vibe init` 4 Process Modes, Isolated vs Overlay Stealth Wizard, Bilingual `[F1]` Help & Stealth SDD CLI Discovery

**Wave:** 3 (branch `sdw/SDW-03`, parallel with `SDW-04`)
**Depends on:** `SDW-02` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`

## Allowed Write Area (Strictly Disjoint from `SDW-04`!)
- `crates/vibe-cli/src/cli/init.rs`
- `crates/vibe-cli/src/cli/change.rs` *(flatten `TargetPairArgs` ONLY on leaf change verb structs, NEVER outer `ChangeArgs`!)*
- `crates/vibe-cli/src/cli/change/op.rs`
- `crates/vibe-cli/src/cli/change/write.rs`
- `crates/vibe-cli/src/cli/coverage.rs`
- `crates/vibe-cli/src/cli/inspect.rs`
- `crates/vibe-cli/src/cli/spec.rs`
- `crates/vibe-cli/src/cli/pkg.rs` *(594 lines — add `<= 4` lines via flattened `TargetPairArgs`)*
- `crates/vibe-cli/src/cli/target_pair.rs` *(new: `#[derive(Debug, Clone, Default, clap::Args)] pub struct TargetPairArgs { #[arg(long = "vibe-dir")] pub vibe_dir: Option<PathBuf>, #[arg(long = "source-dir")] pub source_dir: Option<PathBuf> }`)*
- `crates/vibe-cli/src/cli.rs` *(declare `mod target_pair; pub use target_pair::*;`)*
- Narrow `InstallArgs` literal updates ONLY (`target_pair: Default::default()`):
  - `crates/vibe-cli/src/cli/lifecycle.rs`
  - `crates/vibe-cli/src/commands/cache/add.rs`
  - `crates/vibe-cli/src/commands/remap/packages.rs`
  - `crates/vibe-cli/src/commands/reinstall/inputs.rs`
  - `crates/vibe-cli/src/commands/update/inputs.rs`
  - `crates/vibe-cli/src/commands/install/global_mcp.rs`
  - `crates/vibe-cli/src/commands/install/flag_tests.rs`
  - `crates/vibe-cli/src/commands/install/direct/tests.rs`
- `crates/vibe-cli/src/commands/mod.rs` *(declare `pub(crate) mod stealth_select;`)*
- `crates/vibe-cli/src/commands/stealth_select.rs` *(new shared CLI stealth/explicit-pair resolver)*
- `crates/vibe-cli/src/commands/init/mod.rs` *(587 lines — keep `< 595` by extracting into `process_plan.rs`!)*
- `crates/vibe-cli/src/commands/init/process_plan.rs` *(new: unified 4-process + dialect + stealth placement planner)*
- `crates/vibe-cli/src/commands/init/dialect.rs`
- `crates/vibe-cli/src/commands/init/stealth.rs`
- `crates/vibe-cli/src/commands/init/root_role.rs`
- `crates/vibe-cli/src/commands/init/help.rs`
- `crates/vibe-cli/src/commands/init/root_role_tests.rs`
- `crates/vibe-cli/src/commands/check.rs`
- `crates/vibe-cli/src/commands/dialect.rs`
- `crates/vibe-cli/src/commands/where_cmd.rs`
- `crates/vibe-cli/src/commands/coverage.rs`
- `crates/vibe-cli/src/commands/facts.rs`
- `crates/vibe-cli/src/commands/change/**` (`mod.rs`, `home.rs`, `pin.rs`, `apply.rs`, `close.rs`, `review.rs`, `new.rs`, `op.rs`, `ask.rs`, `answer.rs`, `questions.rs`, `rebase.rs`)
- `crates/vibe-cli/src/commands/install/mod.rs`
- `crates/vibe-cli/src/commands/install/direct.rs` *(578 lines — keep `< 595` by extracting target mirror helper into `install/stealth_mirror.rs`!)*
- `crates/vibe-cli/src/commands/install/stealth_mirror.rs` *(new)*
- `crates/vibe-cli/src/commands/spec/mod.rs` *(resolve `TargetPairArgs` before dispatching `new`/`fmt`)*
- `crates/vibe-cli/src/commands/spec/new.rs`
- `crates/vibe-cli/src/commands/spec/fmt.rs`
- `crates/vibe-cli/src/commands/spec/fmt/preflight.rs`
- `crates/vibe-cli/src/commands/spec/target.rs`
- `crates/vibe-cli/tests/cli_stealth_dialects.rs` *(new integration test suite)*

**FORBIDDEN (owned by `SDW-04`):** `crates/vibe-wt/**`, `commands/wt/**`, `commands/agent/**`, `commands/workspace_tui/**`.

## Required Deliverables
1. **4 Process Modes + Isolated/Overlay Stealth in `vibe init`:**
   - Add `--process-mode <vibesdd|classic|openspec|speckit>` (`InitProcessMode` ValueEnum) and `--stealth-specs <isolated|overlay>` (`InitStealthSpecs` ValueEnum) to `InitArgs`.
   - Retain `--dialect <openspec|speckit>` as compatible spelling (matching pairs accepted; contradictions refused before any writes; `--stealth-specs` refused on non-stealth or non-dialect projects).
   - **Fix the early-return bug:** remove the `if let Some(dialect)` bypass before stealth dispatch in `init/mod.rs`; run unified `process_plan` for BOTH Normal and Stealth!
   - Write `[project].process_mode = "vibesdd" | "classic" | "openspec" | "speckit"` on newly created `[project]` manifests (preserving legacy manifests on re-init without silent migration!).
   - For OpenSpec/SpecKit with `--stealth-specs overlay` (`SourceAnchor::Target`): write `anchor = "target"` on the `[[project.sources]]` row; do NOT create `vibe.toml` or `vibevm/` in `<source_dir>`.
   - **Brownfield Overlay adoption (`init/dialect.rs`):** when `anchor == Target`, if `<source_dir>/openspec/config.yaml` or `<source_dir>/.specify/memory/constitution.md` already exists as a regular file, preserve its existing team bytes verbatim (report `Kept`, NEVER fail with `"conflicting seed"`!) and lower into `<vibe_dir>/.vibe/mirrors/<checkout_key>/<mount>`!
   - **Interactive wizard flow & bilingual EN/RU `[F1]` help (`init/help.rs`):**
     - Rename `InitField::Location` label clearly to `Storage mode (normal / stealth)` / `Режим хранения (обычный / stealth)`.
     - Add `InitField::ProcessMode` (`VibeSDD` default, `VibeVM Classic`, `OpenSpec + VibeVM Extensions`, `SpecKit + VibeVM Extensions`) with clear EN/RU `[F1]` explanation of each process and pros/cons.
     - Add `InitField::StealthSpecs` (`Isolated Stealth / Полный стелс` vs `Overlay Stealth / Стелс-надстройка`) shown ONLY for Stealth + (OpenSpec or SpecKit), smart-defaulting to `Overlay Stealth` when `<source_dir>/openspec` (for OpenSpec) or `<source_dir>/.specify` (for SpecKit) already exists, else `Isolated Stealth`, with rich EN/RU `[F1]` pros/cons & worktree explanation!
2. **Shared stealth & `--source-dir`/`--vibe-dir` CLI resolution (`commands/stealth_select.rs`):**
   - Flatten `TargetPairArgs` (`--vibe-dir`, `--source-dir`) onto `vibe check`, `vibe change *`, `vibe dialect check`, `vibe install`, `vibe coverage`, `vibe where`, `vibe spec new|fmt`.
   - Route those commands through `Workspace::discover_selected_with_stealth` so running `vibe check`, `vibe change list|show|check|pin|apply|close`, `vibe dialect check`, `vibe install`, `vibe coverage`, `vibe where` directly inside a stealth checkout (or with explicit `--source-dir`/`--vibe-dir`) transparently resolves both `vibe_root` and `bound_target`!
   - Preserve `--global` check isolation (refuse `--source-dir`/`--vibe-dir` alongside `--global`).
   - Update `commands/change/pin.rs` to write pins into `plan.source_root` (not hardcoded `selected.selected_root`).
   - Update `commands/check.rs` to pass `selected.bound_target.as_deref()` into `vibe-check` mirror checks.
   - Update `commands/install/direct.rs` to pass `bound_target` into `reconcile_dialect_mirrors_anchored`.

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on all modified/created files; every file `< 600` physical lines (`cli/pkg.rs`, `init/mod.rs`, `install/direct.rs` strictly `< 600`!).
2. Focused new integration tests in `crates/vibe-cli/tests/cli_stealth_dialects.rs`:
   - `init_four_process_modes_normal_and_stealth`
   - `init_openspec_isolated_and_overlay_stealth_brownfield`
   - `init_speckit_isolated_and_overlay_stealth_brownfield`
   - `stealth_check_change_pin_apply_close_from_source_dir_and_two_worktrees`
   - `explicit_vibe_dir_and_source_dir_without_persistent_binding`
3. `TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe commands::init::`
4. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_stealth_dialects --test cli_stealth_override --test cli_dialect_mirror --test cli_change_dialect --test cli_change_pin_openspec --test cli_change_apply_openspec --test cli_change_close_openspec --test cli_init --test foundation_init`
5. `cargo check --locked -p vibe-cli --all-targets`
6. `cargo xtask fs-guard check` (`0 stale`) and `cargo xtask conform check` (`0 new`).
7. Commit locally on `sdw/SDW-03` (zero AI attribution, NO `git push`).
