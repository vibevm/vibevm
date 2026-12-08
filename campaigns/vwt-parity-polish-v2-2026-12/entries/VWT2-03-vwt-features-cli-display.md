##subagent-quiet-clause

# Entry VWT2-03 — Manifests & `vibe-wt` Cargo Features, `--help` Fix, CLI Split, `env.rs`, & PROP-060 Display Engine

**Wave:** W1 (independent — sole owner of Cargo manifests & `Cargo.lock` in W1!)  
**Branch:** `vwt2/VWT2-03`  
**Owned Write Surface (strict):**
- `Cargo.toml` (ONLY add `minijinja = { version = "=3.1.0", default-features = false, features = ["builtins", "debug", "fuel", "json", "serde"] }` to `[workspace.dependencies]`) and `Cargo.lock`
- `crates/vibe-reflink/Cargo.toml` (pre-wire `libc = { workspace = true }` under `[target.'cfg(target_os = "linux")'.dependencies]` and enable `Win32_System_Threading` on existing Windows `windows-sys` dep so `VWT2-01` in W2 causes zero `Cargo.lock` churn!)
- `crates/vibe-wt/Cargo.toml`
- `crates/vibe-wt/src/{lib.rs,error.rs,env.rs,cli.rs,cli/**,display/**}`
- Minimal `Option<String>` compatibility hunk ONLY in `crates/vibe-wt/src/ops_switch.rs` and `crates/vibe-cli/src/commands/wt.rs` (match `Some(target)` → unchanged domain flow, `None` → explicit `FeaturePending`/`Unavailable` diagnostic until W4a!) so `cargo check -p vibe-cli --all-targets` stays 100% green at the end of W1!
- Empty compiling module stubs (`pub mod` in `lib.rs` + minimal `mod.rs`/`.rs` stubs) for Wave 2/3 parallel modules (`template`, `cache`, `forge`, `list`, `step`, `lock_guard`, `picker`, `recover`, `ops_promote`, `ops_relocate`) so Wave 2 & Wave 3 workers NEVER touch `lib.rs`, `Cargo.toml`, or `Cargo.lock`!

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A4/B2)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-1-storage-display.md` (§B2)
3. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-2-vwt-ux-features.md` (§A4, §Budget)
4. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/cold-skeptic.md` (§1, §4, §5)
5. `Cargo.toml`, `crates/vibe-reflink/Cargo.toml`, `crates/vibe-wt/Cargo.toml`, `crates/vibe-wt/src/{lib.rs,error.rs,env.rs,cli.rs,cli/dispatch.rs,ops_switch.rs}`, `crates/vibe-cli/src/commands/wt.rs`

## Deliverables
1. **Workspace & `vibe-reflink`/`vibe-wt` Cargo Manifests (Frozen Decision 1A):**
   - Add `minijinja = { version = "=3.1.0", default-features = false, features = ["builtins", "debug", "fuel", "json", "serde"] }` (Apache-2.0) to root `[workspace.dependencies]`.
   - In `crates/vibe-reflink/Cargo.toml`: add Linux `libc = { workspace = true }` and Windows `windows-sys` feature `Win32_System_Threading` (zero code edits to `vibe-reflink/src`).
   - In `crates/vibe-wt/Cargo.toml`:
     - Explicitly mark optional deps `optional = true`!
     - `default = ["tui", "jinja", "forge-http"]`
     - `tui = ["dep:console", "dep:indicatif", "dep:dialoguer", "dep:ratatui-core", "dep:ratatui-widgets", "dep:ratatui-crossterm"]`
     - `jinja = ["dep:minijinja"]`
     - `forge-http = ["dep:reqwest"]` (workspace `reqwest` already enables `blocking`, `json`, `rustls-tls`, `rustls-tls-native-roots`).
     - Always-on lightweight workspace deps already locked: `url`, `chrono`, `regex`, `[target.'cfg(unix)'.dependencies] libc`, `[target.'cfg(windows)'.dependencies] windows-sys` (`Win32_Foundation`, `Win32_System_RestartManager`, `Win32_System_Threading`, `Win32_System_JobObjects`).
   - Preserve standalone law: ZERO `vibe-*` deps other than `vibe-reflink` and neutral `specmark`!
2. **A4 (`vwt --help` Doctest Leak Fix):**
   - Add `long_about = None` on `WtCli`'s `#[command(...)]`.
   - Add `CommandFactory` tree-walk test asserting ZERO Rustdoc code fences (` ``` `) or `use clap::Parser` leak in any `-h` or `--help` across all visible and hidden subcommands.
3. **Complete Frozen CLI Grammar & Submodule Split (Decisions 2A, 3A, 4C):**
   - Split `crates/vibe-wt/src/cli.rs` into `cli/mod.rs`, `cli/shell.rs`, `cli/step.rs`, `cli/hooks.rs`, `cli/trash.rs`, `cli/dispatch.rs` (every file ≤ 600 LOC!).
   - Global flags on `WtCli`: `--plain` (hidden alias `--simple`, reading `VWT_PLAIN=1`), `--offline`, keeping existing `--json`, `-v`, `-y/--yes` (hooks-only), `-C`, `--config`.
   - Freeze FULL subcommand/flag grammar cleanly (so Wave 2/3 workers consume real typed args without editing `cli/`):
     - `switch [target]` (`SwitchArgs.target: Option<String>` + minimal compat match in `ops_switch.rs` & `vibe-cli/src/commands/wt.rs`!).
     - `shell install|uninstall [bash|zsh|fish|powershell]` (`--dry-run`, **`--apply`** [strictly isolated from global hook `-y/--yes`!], `--profile`).
     - `eval <template>` (`--branch`, `--slot`, `--context path|hook|text`).
     - `hooks status [run-id]` / `hooks logs <run-id> [--follow]` / `hooks cancel <run-id>`, plus `--wait` / `--foreground` / `--background` where applicable.
     - `step diff [target]` (`--base`, `--stat`, `--files`, `--working-tree`, `--committed`, `--dry-run`)
     - `step rebase [target]` (`--dry-run`)
     - `step squash [target]` (`--keep-message`, `-m/--message`, `--edit`, `--dry-run`)
     - `step push [target]` (`--remote`, `--to`, `--force-with-lease`, `--allow-dirty`, `--dry-run`) & `step publish [target]` (`--remote`, `--to`, `--force-with-lease`, `--allow-dirty`, `--dry-run`)
     - `step promote [branch]` (`--dry-run`, `--wait`)
     - `step relocate [worktree]` (`--to`, `--reapply-template`, `--dry-run`, `--wait`, `--force`)
     - `trash status` / `trash empty` (`--wait`, `--dry-run`)
     - `statusline` (`--format ansi|plain|json|tmux`)
     - `recover`
     - `list` scale flags (`--limit`, `--sort`, `--stale`, `--only-dirty`, `--only-merged`, `--disk`, `--ci`)
     - `remove` flags (`--reap`, `--kill-holders`, `--wait`)
     - Hidden `internal complete --shell <shell> --index <usize> -- <argv...>` & `internal run-pipeline --digest <hex>`.
4. **Secure `env.rs` Expansion:**
   - Add typed non-secret snapshot fields to `WtEnv`: `plain`, `no_color`, `term`, `zdotdir`, `xdg_config_home`, `shell`, `repo_root_hint`, `orca_handle_present` (alongside existing `pwd`, `shell_cwd`, `directive_cd_file`).
   - Add non-`Debug` `SecretToken` + scoped `resolve_forge_token(var_name: &str) -> Option<SecretToken>` strictly inside `env.rs` — NEVER add bearer tokens to `WtEnv`!
5. **B2 — PROP-060 Harmonized Display Engine (`crates/vibe-wt/src/display/`):**
   - `DisplayPolicy` resolved once from flags + stream TTYs + `WtEnv` (`Rich`, `Ascii`, `Plain`, `Json`, `Quiet`), matching `vibe install`'s PROP-060 visual palette (`●/*`, `✓/+`, `✗/x`, `○/-`, `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` / `|/-\\` 120ms, bar width 16 `━╸ `, dim elapsed, blue/green/red/yellow ANSI roles, stderr-only progress, automatic ASCII fallback, `tui`-gated `indicatif`/`console` with clean text fallback when `--no-default-features`).
   - Add a `WtError::FeatureUnavailable { feature, action, hint }` variant citing `spec://...` + fix hint for disabled Cargo features.
6. **Accessible Module Stubs in `lib.rs`:**
   - Export `pub mod display; pub mod template; pub mod cache; pub mod forge; pub mod list; pub mod step; pub mod recover; pub mod lock_guard; pub mod picker; pub mod ops_promote; pub mod ops_relocate;` with minimal compiling `mod.rs`/`.rs` stubs so Wave 2 & 3 workers never edit `lib.rs`.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest (including under `--no-default-features`!).
- Run ALL feature isolation checks:
  - `rustfmt --edition 2024 --check <touched files>`
  - `cargo test -p vibe-wt` (default all features)
  - `cargo test -p vibe-wt --no-default-features` (lean!)
  - `cargo check -p vibe-wt --no-default-features --features tui`
  - `cargo check -p vibe-wt --no-default-features --features jinja`
  - `cargo check -p vibe-wt --no-default-features --features forge-http`
  - `cargo check -p vibe-cli --all-targets`
  - `cargo test -p vibe-cli --lib mcp_inventory` (nonzero executed cases!)
  - `cargo xtask fs-guard` & `cargo xtask conform` (zero NEW findings!)
- Commit cleanly on `vwt2/VWT2-03` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
