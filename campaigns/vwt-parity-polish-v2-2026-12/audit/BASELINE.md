# Mode 1 Audit Baseline — `vwt-parity-polish-v2-2026-12`

**Pinned HEAD:** `a4eddc4c89589a5fddeb24df170e33903db788ed` (`main`, local, 9 commits ahead of `origin/main`)  
**Audit Date:** 2026-12-08  
**Audit Method:** 4 parallel read-only Orca scouts (`claude-fable-5-2[1m]` on `vibevm-builder-6..9`) + live GitVerse API web verification. Zero tracked product files modified.

---

## 1. Current Codebase Facts (Source-Verified)

### 1.1 `crates/vibe-wt` (Standalone `vwt`)
- **Direct dependencies (`crates/vibe-wt/Cargo.toml:16-28`):** 12 crates (`clap`, `dirs`, `glob`, `serde`, `serde_json`, `sha2`, `specmark`, `tempfile`, `thiserror`, `toml`, `vibe-reflink`, `walkdir`). Currently **no `[features]` table**, no HTTP client, no TUI/display crates, no Jinja engine.
- **File LOC budget (`conform.toml:16` hard cap = 600 LOC/file):**
  - Highest existing files: `ops_merge.rs` (556), `hooks.rs` (514), `slots.rs` (498), `hydrate.rs` (495), `cli.rs` (476), `ops_remove.rs` (466), `shell.rs` (462), `ops_trash.rs` (445), `ops_switch.rs` (429), `ops_inspect.rs` (358), `config.rs` (336), `error.rs` (275), `env.rs` (192).
  - **Consequence:** Every new feature family (`cli/`, `shell/`, `template/`, `hooks/`, `picker/`, `step/`, `list/`, `cache/`, `forge/`, `lock_guard/`, `display/`, `recover.rs`) MUST be split into clean submodules ≤ 600 LOC from day one.
- **Ambient env isolation (`conform.toml:244-246`):** All `std::env::var*` reads in `vibe-wt` are strictly confined to `crates/vibe-wt/src/env.rs`. `WtEnv` currently derives `Debug, Clone` (`env.rs:25-42`) — bearer tokens MUST NEVER be stored as plain fields on `WtEnv`.
- **Existing `vwt --help` doctest leak (A4):** Verified live via debug binary + isolated `clap 4.6.1` probe — ONLY `WtCli` (`crates/vibe-wt/src/cli.rs:58-75`) leaks Rustdoc code fences into `--help`; adding `long_about = None` on `WtCli` fixes it cleanly while keeping all compiled doctests intact.
- **Existing wire & behavior facts:**
  - Shell wrapper CD channel is **`VWT_DIRECTIVE_CD_FILE`** (carries a single raw path, never shell code; `shell.rs:104-113`, `env.rs:29-35`).
  - `ops_remove.rs` + `ops_trash.rs` ALREADY implement 6 removal gates, Windows CWD release, same-volume staging to `.git/vwt/trash/`, targeted admin unlink, and background trash draining (`ops_remove.rs:184-255`, `ops_trash.rs:142-269`).
  - `ops_trash/nofollow.rs:70-82` ALREADY implements the exact `is_symlink_or_junction(&Metadata)` logic we want to lift into `vibe-reflink`.
  - Hook approvals (`config/approvals.rs:198-225`) currently match exact `(repo_key, raw_template)` strings, NOT SHA-256 plan digests.
  - `SwitchArgs.target` is currently `String` (required, `cli.rs:175-183`).
  - Listing lives in `ops_inspect.rs:218-290` (synchronous serial loop; no standalone `ops_list.rs`).

### 1.2 `crates/vibe-reflink`, `crates/vibe-workspace`, `crates/vibe-install`
- **`vibe-reflink` (`tree.rs:44-85`, `platform/macos.rs:37-73`):** `macos::clonefile_entry` already exists; insertion point for directory-level `clonefile(2)` is between `tree.rs:73` and `:75`. `LinkOptions` is `pub` + `Copy` (`mode.rs:95-120`); `CopyStats` has file/byte counters only (`mode.rs:203-221`) — additive `link_tree_with(..., &TreeRun<'_>) -> Result<TreeSummary, LinkError>` preserves 100% API compatibility.
- **Linux `libc` / Windows `windows-sys`:** `vibe-reflink` currently uses `rustix` on Linux (not `libc`), `libc` on macOS, and `windows-sys` with Foundation/FileSystem/IO/Ioctl on Windows (`crates/vibe-reflink/Cargo.toml:18-31`). Workspace `Cargo.toml` already locks `libc = "0.2"` and `windows-sys = "0.61.2"`.
- **CAS & linking policy:**
  - `storage.toml` (`crates/vibe-core/src/storage.rs:88-93`) currently has ONLY `[[library]]` and rejects unknown fields (`1.0.15` compatibility!). Existing linking policy tiers live in `crates/vibe-core/src/user_config/linking.rs:213-223`: `CLI > .vibe/settings.local.toml > project manifest > user config > auto`.
  - `vibe-workspace/src/install.rs:301-391` owns slot integrity, reconciliation, and rollback. CAS belongs **below** workspace admission/integrity (not around `vibe-install`), keeping `vibe-install`'s `fs-guard` invariant intact.
  - `crates/vibe-cli/src/commands/wt.rs:251-274` currently gates donor hydration on raw `Option<Vec<u8>>` equality of `vibe.lock` (so 1 changed package or timestamp change discards the whole donor, and `None == None` falsely matches!).
  - Full `.is_symlink()` / `REPARSE_POINT` inventory: ~25 production sites across `vibe-wt`, `vibe-workspace`, `vibe-cli`, and `vibe-reflink` (mapped to exact lines in [scout-1-storage-display.md](raw/scout-1-storage-display.md)).

### 1.3 `crates/vibe-cli` Global Surface & PROP-060 Display
- **Global CLI flags (`crates/vibe-cli/src/cli.rs:140-235`):** ALREADY defines `--plain`, `--json` (conflicts with `--plain` and `--quiet`), `--quiet`, `--verbose`, `--no-progress`, `--progress-format`, `--agent-mode` (**already taken for lifecycle execution, NOT display!**), `--unattended`, `--offline`.
- **Network authority (`Cargo.toml:161-163`):** `vibe-net` (depends on `vibe-core`) is sole owner of corporate proxy, `[proxy] ca_file`, and managed `px`.
- **PROP-060 display grammar (`output/language/glyphs.rs`, `roles.rs`, `progress.rs`):** `●/*`, `✓/+`, `✗/x`, `○/-`, `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` / `|/-\\` at 120 ms, bar width 16 `━╸ `, dim elapsed, blue accent / green OK / red fail / yellow warn (no RGB), progress strictly on stderr.
- **MCP inventory gate (`crates/vibe-cli/src/cli/mcp_inventory_tests.rs:161-293`):** Exhaustive visible-leaf classifier with zero-dead and zero-orphan enforcement. `wt` prefix rule catches new `wt` leaves (should add explicit overrides for destructive/interactive leaves like `wt shell install`, `wt hooks cancel`, `wt statusline`); **`workflow list` WILL fail** unless explicitly classified!

### 1.4 Workspace Locked Dependencies Relevant to Campaign 2
- **Already in `Cargo.toml` / `Cargo.lock`:** `console 0.16.6`, `indicatif 0.18.6`, `dialoguer 0.12.0`, `ratatui-core 0.1.2`, `ratatui-widgets 0.3.2`, `ratatui-crossterm 0.1.2`, `reqwest 0.12.28` (`blocking`, `json`, `rustls-tls`, `rustls-tls-native-roots`), `url 2`, `chrono 0.4`, `regex 1`, `libc 0.2`, `windows-sys 0.61.2`.
- **New crate required:** `minijinja = "=3.1.0"` (Apache-2.0, `default-features = false, features = ["builtins", "debug", "fuel", "json", "serde"]`) — explicitly requested by owner (#4). Zero other new external crates needed (parallel `COPY_POOL` uses zero-dep `std::thread::scope`, fuzzy scorer is in-crate!).

### 1.5 VibeSDD 5 UX Fixes (Exact Root Locations)
1. `workflow diagnose` 149 KB dump + missing `workflow list`: `crates/vibe-workflow/src/diagnose.rs:28-48`, `diagnose/import.rs:13-41`, `crates/vibe-cli/src/commands/workflow/render.rs:21-45`, `cli/workflow.rs:42-51`.
2. `vibe units` hiding root cause & dropping valid docs: `crates/vibe-requirements/src/sources.rs:257-279,303-319`, `units/query.rs:263-289`, `units/text.rs:15-31`, `crates/vibe-cli/src/commands/units.rs:28-38`.
3. `change op add-doc` / `drop`, `--parent` + `fold-would-reformat` in `change check`, stub detection in `non-empty-artifact`: `crates/vibe-cli/src/cli/change/op.rs:47`, `crates/vibe-requirements/src/change/fold/{plan.rs:63-94,preflight.rs:61-104}`, `change/check.rs:81-115,217-259`, `process.rs:551-589`, `process/gate_files.rs:23-47`.
4. `xtask specmap --check --with-change <ID>`: `xtask/src/specmap.rs:16-89`.
5. Global `-h` bloat, `[open]`/`[closed]` in `change list`, honest `already closed` in `process status`: `crates/vibe-cli/src/cli.rs:180-291`, `crates/vibe-requirements/src/change/report.rs:55-72,249-279`, `crates/vibe-cli/src/commands/change/mod.rs:98-117`, `crates/vibe-requirements/src/process.rs:71-77,185-205,321-332`.

### 1.6 Worktrunk Reference (`v0.83.0`, SHA `5534d0f`) Corrections Discovered
- Worktrunk's `skim =5.9.0` picker ALREADY supports Windows (fixed in 5.5.0); our native `ratatui-*` picker wins on zero extra crate bloat, richer 4-tab preview (including Locks/Disk/Slot), and non-blocking 1,500-worktree viewport streaming.
- Worktrunk's `wt step push` is **local** fast-forward integration (`R/src/cli/step.rs:225-242`), NOT remote push.
- Worktrunk's `wt remove --reap` **kills Unix processes** holding CWD (`R/src/git/reap.rs:11-43`, rejected on Windows!) — NOT trash draining.
- Worktrunk's `statusline` runs live `populate_item` (slow) — our cache-only snapshot beats it decisively.
- Worktrunk's 8 SHA caches use plain non-atomic `fs::write` with per-put mtime sweeps (up to 40,000 files) — our fixed-slot set-associative atomic cache (256×8×8 = 16,384 max files) eliminates sweep overhead and temp explosions.
