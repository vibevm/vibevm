# Acceptance — `chg-a691bdac045ce075c07c83b68ad0de9f`

Every criterion below MUST be witnessed by automated tests (plus live E2E verification on the newly built `vibe` and `vwt` binaries) before closing this change:

1. **`vibe-wt` library & standalone `vwt agent` (`UWT-01`):**
   - Non-Jinja petname allocator works under `--no-default-features` and avoids colliding with existing branches/worktrees.
   - `SwitchReport.branch_created` distinguishes new directory on existing branch (`created=true, branch_created=false`) from freshly created branch+directory (`created=true, branch_created=true`); `SwitchOptions.require_new_branch = true` refuses existing branch collisions.
   - `is_branch_integrated_into` reports unmerged commits **before** staging/removing a directory.
   - Standalone `vwt agent <args...>` forwards exact OS argv (including `+wt`, `+merge/force`, `--no-prefix`, `--`, spaces) to sibling `vibe[.exe] wt agent`, refuses recursion when `VIBE_VWT_DELEGATED=1`, and standalone `Ctrl-E` delegates through the same adapter.
   - `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features` pass completely.
2. **Unified `vibe-cli` engine & `wt exec` removal (`UWT-02`):**
   - `vibe wt exec` and `vibe worktree exec` are completely removed and rejected cleanly; `commands/wt_exec.rs` is deleted; `mcp_inventory` and `cli_wt_parity` pass cleanly on `wt agent`.
   - `+` modifier parser witnesses every D3-A rule: `+wt`, `+wt <name>`, `+wt=<name>`, `+wtui`, `+ask`, `+keep`, `+merge`, `+merge/force` (`force_merge=true, force_remove=false`), `+remove`, `+remove/force` (`force_merge=false, force_remove=true`), `+wt claude` usage error, unknown `+typo` refusal, `+wt "multi word"` auto-name + prompt, `+wt -- fix` auto-name + prompt, plain `vibe agent` `--` passthrough vs worktree mode first-`--` consumption, mutually exclusive targets/strategies/forces, and strategy-without-worktree refusal.
   - Unified launch engine preserves named `agents.toml` launchers, full `PROP-076` across all 7 harnesses, universal `use_prefix`, `agy` `hook`/`agent`, stealth overrides, external `vibedeps` store access (`--add-dir`/`--include-directories`/`VIBE_VIBEDEPS_STORE_ROOT`, `--no-store-access`), and pure `--dry-run --json` (zero worktree creation, zero carrier writes, zero harness binary spawns).
   - Post-exit lifecycle safety witnesses every frozen rule (`D1a-1`, `D1b-1`, `D2-A`):
     - Primary & pre-existing worktrees refuse explicit `+remove` / `+remove/force` before launch.
     - Plain `+remove` keeps dirty or unmerged worktrees; `+remove/force` removes run-created unmerged (retaining recovery branch ref + OID) or dirty (with `refs/vwt-backup/...`) and on non-zero exit, still refusing primary/borrowed/lock-holder/SIGINT.
     - Plain `+merge` fast-forwards clean committed branch into launch base and removes via `run_remove_guarded` with `Some(RemovalControls)`; `+merge/force` performs backed-up squash/rebase when dirty/diverged, still refusing conflicts/non-zero exit/primary/borrowed/lock-holder.
     - Non-TTY / `--quiet` `+ask` degrades safely to `+keep` without reading stdin.
   - All modified production `src/**` files stay strictly `< 600` lines; `cargo xtask conform check` reports 0 new findings; `cargo xtask fs-guard check` reports 0 violations.
3. **Final gates & live E2E (`UWT-03`):**
   - `PROP-074`, `PROP-076`, `docs/system-prompt/README.md`, `specmap.json` updated (0 suspects, 0 orphans, 0 unresolved host edges).
   - Windows `x86_64-pc-windows-gnu` cross-check passes across `vibe-wt` and `vibe-cli`.
   - Live E2E on newly built `target/debug/vibe` and `target/debug/vwt` proves `vibe agent agy +wt +keep`, `vwt agent agy --dry-run --json`, `vibe wt agent --dry-run --json`, and `vibe wt exec` rejection.
