##subagent-quiet-clause

# Entry VWT2-10 — Final Standalone `vwt` Dispatch Wiring & Full/Lean E2E Matrix

**Wave:** W4a (depends on W2 & W3; strictly precedes W4b `VWT2-11`)  
**Branch:** `vwt2/VWT2-10`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/cli/dispatch.rs` (and private `crates/vibe-wt/src/cli/dispatch/*.rs` submodules to stay ≤ 600 LOC/file!)
- `crates/vibe-wt/src/main.rs` (if needed)
- `crates/vibe-wt/tests/**` (new/updated E2E CLI tests)

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (full contract)
2. `crates/vibe-wt/src/cli/**` & `crates/vibe-wt/src/lib.rs`
3. ALL W2/W3 handler modules you are wiring: `crates/vibe-wt/src/{display,template,hooks,cache,forge,list,shell,recover,step,lock_guard,ops_promote,ops_relocate,ops_remove,ops_trash,picker,ops_switch,hydrate}/**`
4. `crates/vibe-wt/tests/**`

## Deliverables
1. **Complete `cli/dispatch` Wiring:**
   - **Pre-Git Fast Path for `vwt statusline`:** Route `WtCommand::Statusline` BEFORE any Git-based startup discovery or `recover` call (using pre-resolved `VWT_REPO_ROOT` / bounded `.git` file read to locate `<common>/vwt/cache/v1/statusline/{bucket:02x}.json`), guaranteeing **ZERO git subprocesses** on warm hit OR cache miss!
   - Resolve `DisplayPolicy` once at startup (honoring `--plain`, hidden `--simple`, `VWT_PLAIN=1`, `--json`, `--quiet`, `--offline`, TTY, `NO_COLOR`).
   - Run `recover::resolve_startup_cwd` BEFORE repo dispatch (bypassing for `--help`, `--version`, `statusline`, `shell install|uninstall`, `internal complete`; auto-recovering read verbs via `VWT_DIRECTIVE_CD_FILE` and recover-and-stopping mutating verbs!).
   - Wire EVERY Wave 2/3 handler cleanly, including:
     - Inject real `lock_guard` summary callback into `picker` Preview Tab `[4] Locks`.
     - Connect real `hooks` run-index badges into `list`.
     - Export clean public `pub struct HostHooks<'a>` (carrying optional `transport: Option<&'a dyn HttpTransport>`, `exec_agent: Option<&'a dyn Fn(&Path) -> Result<(), WtError>>`, `display_override: Option<DisplayPolicy>`, `offline: bool`) and `pub fn run_from_args_with_host(cli: WtCli, env: &WtEnv, host: &HostHooks<'_>) -> Result<i32, WtError>` while preserving legacy `run_from_args` 100% unchanged! Compile an integration test calling `run_from_args_with_host` with a fake `HttpTransport` and fake `exec_agent` callback so `VWT2-11` has a rock-solid verified API.
2. **Comprehensive Standalone E2E Matrix (`crates/vibe-wt/tests/`):**
   - Full `CommandFactory` help test (zero doctest markers anywhere).
   - Paired rich vs `--plain` vs `--simple` vs `--json` output tests (asserting zero ESC/CR/spinners in `--plain`, valid single JSON document in `--json`).
   - Real git-repo E2E tests for: `eval`, `shell install --dry-run / --apply / uninstall` (proving global `-y` hook flag does NOT authorize RC writes!), `internal complete`, real child spawn `hooks run-pipeline` + `hooks status/logs/cancel`, `step diff/rebase/squash`, `step push` (proving default advances local ref only) AND `step push --remote` / `step publish` (against a local bare test remote verifying `--force-with-lease` succeeds on match and rejects stale lease!), `step promote`, `step relocate` (same-volume, cross-device fault injection, AND Orca-managed refusal even with `--force`), `trash status/empty`, `remove --reap` vs opt-in `--kill-holders`, `statusline` (0 git spawns on miss + warm p95 < 20 ms check), deleted-CWD `recover`, AND feature-isolation gates (`default`, `--no-default-features`, `--features tui`, `--features jinja`, `--features forge-http`)!

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; include `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");` at the top of every new `crates/vibe-wt/src/**/*.rs` file so `specmap` finds zero orphans!
- Note from W2/W3 implementations: wire `list::{progressive_list, statusline}` (pre-Git fast path for `statusline`!), `hooks::runner::{launch_pipeline, run_pipeline, hook_status, hook_logs, cancel_hook}`, `template::snapshot::eval_repository_template`, `shell::{configure, complete}`, `recover::resolve`, `step::run`, `ops_promote::promote`, `ops_relocate::{relocate, template_destination}`, `ops_remove::run_remove_guarded`, `ops_trash::{trash_status, trash_empty}`, `picker::run_picker` (injecting real `lock_guard` summary callback!), and `ops_switch::{run_switch_with_options, run_init_with_display}`. Keep positive ownership release semantics (never default unknown ownership to Released!).
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt`, `cargo test -p vibe-wt --no-default-features`, `cargo clippy -p vibe-wt --all-targets -- -D warnings`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-10` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
