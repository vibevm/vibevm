# Frozen Contract — Cycle B: `vibe-files-and-shell-2026-12`

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL`
- **Base Commit:** `41599e273`

---

## B1 — Three Launch Modes (`+full`, `+zen`, `+simple`), Unified Prefs & `+simple → +full` Escalation

1. **ShellMode vs LaunchMode:**
   - `WorkspaceApp` holds live `ShellMode::{Full, Zen}` (never a third `Simple` shell state).
   - `Full` splits `bar(1), content(rest)`; `Zen` hides the top chrome completely (`content = area`, clearing stale chrome hits/hover!).
   - **Auto-escalation `Zen → Full`:** Every cross-tab navigation passes through ONE guarded `WorkspaceApp::navigate(target, intent)` seam (keyboard digits `1..7`, `Alt+1..7`, `F9`, `F4` outside Files, mouse chrome clicks, `F1` Search Everywhere, `Files` `o`/`w`, `Worktrees` `Enter`/`F`, `Settings` deep-links, `runtime_project` switch). Same-screen actions, modals, and failed/refused transitions leave `Zen` intact; any committed switch to a different `Screen` promotes `Zen → Full` with a concise localized toast!
   - **Manual toggle (`ToggleShellMode`):** Matches `Press` of `(CONTROL|SHIFT, z|Z|я|Я)`, Unix CSI-u shifted `(CONTROL, Z|Я)`, `(ALT, z|Z|я|Я)` (plus `ALT|SHIFT` uppercase), `F11`, clickable chrome pill in `Full`, and `Action::ToggleShellMode` in `F1`. Plain `Ctrl+Z` is NEVER bound. Do NOT push a duplicate Kitty stack around `WorkspaceApp` (`rat-salsa` already owns it).
   - **EN/RU physical-key command matching:** Helper maps Cyrillic ЙЦУКЕН physical counterparts (`я↔z`, `ц↔w`, `щ↔o`, `ф↔a`, `а↔f`, `о↔j`, `л↔k`, `з↔p`, `ь↔m`, `т↔n`, `с↔c`, `р↔h`, `м↔v`) for command keys ONLY — never transliterating text inputs, filters, search queries, or pasted text.
2. **Ratified 7-Tab Order (`Screen::ORDER` single descriptor table):**
   - `[1] Tree`, `[2] Worktrees`, `[3] Files`, `[4] Repos`, `[5] Network`, `[6] Contribute`, `[7] Settings` (chrome compact `Prefs`, wire serde identity `settings` preserved!).
   - Generate chrome labels/hits, digit/Alt-digit shortcuts, `F4` cycle, `F1` `Action::Open`, `help_modal`, and `← [6] Contribute` return pill from `Screen::ORDER`. Preserve the 5 bare-Tree golden snapshots byte-for-byte!
3. **Unified Settings (`Scope::User`, registered in `tree/tui/settings/` + `[7] Prefs`):**
   - `vibe.ui.default_mode` = `full | zen | simple` (default `full`) — editable under `Appearance → Startup mode` AND via CLI `--default-mode <value>`.
   - `vibe.worktrees.color_heuristic` = `bool` (default `true`) — editable under new `Worktrees` group in `[7] Prefs`.
   - `vibe.worktrees.monochrome_role` = `accent | vibe-orange | love | gold | foam | rose` (default `accent`).
   - `vibe.worktrees.default_view` = `auto | list | bricks | treemap` (default `auto`, honored by Cycle C).
   - `vibe.worktrees.family_mode` = `bool` (default `true`, honored by Cycle C).
   - CLI `--default-mode <value>` on `vibe tree`, `vibe files`, `vibe wt` / `vibe worktree` persists via a fallible L1 writer and exits cleanly (usable without project/TTY; rejected alongside `+full`/`+zen`/`+simple` or a mutation verb!).
   - One-shot `+full`, `+zen`, `+simple` override `default_mode` for that launch without persisting. Precedence: explicit `+mode` > resolved `vibe.ui.default_mode` > `full`. For `vibe files`, explicit second pane path with `+simple` is rejected with a `+full/+zen` hint rather than silently dropped; `--` escapes literal `+zen` paths.
4. **`+simple` Picker Escalation (`crates/vibe-wt/src/picker/**`):**
   - Add `PickerOutcome::OpenFull(PathBuf)` triggered in `Nav` mode by `[F]` (`f`/`F`/`а`/`А`) or the Zen/Full chord (`Ctrl+Shift+Z` / `Ctrl+Shift+Я` / `Alt+Z` / `F11`) when a worktree row is highlighted (empty selection shows a clear status hint; `Query`/`Name` accept literal letters!).
   - Manage optional Kitty keyboard enhancement push/pop cleanly inside picker's `tui`-gated stderr guard (popped before drop/return/unwind).
   - Add `HostHooks.open_full: Option<&'a dyn Fn(&Path) -> WtResult<()>>` (invoked AFTER `run_picker` drops its terminal guard — never emitting `cd`, hooks, or hydration!).
   - In `vibe-cli`: `open_full` launches `WorkspaceApp` in `(Screen::Worktrees, ShellMode::Full, selected_path)`.
   - In standalone `vwt`: `open_full` (and `vwt +full` / `+zen` / `--default-mode`) delegates one-hop to validated sibling `vibe wt -C <selected> +full` reusing `agent_forward`'s sibling resolver & loop guard! Explicit `vwt +simple` runs locally even without sibling. Keep `--no-default-features` green with zero `vibe-cli` dependency!

---

## B2 — `PROP-037` Color & Glyph System (All 7 Palettes × 4 Tiers)

1. **Append `Role::VibeOrange`** at the end of `Role` (without reordering prior discriminants) across ALL 7 shipped palettes (Rosé Pine, Catppuccin Mocha/Macchiato/Frappé/Latte, Misanthropic Light/Dark), keeping all existing locked base/derived values unchanged!
2. **Rainbow & Perceptual Shade Ramp:**
   - Object-safe `Palette::rainbow(&self) -> &[Rgb; 8]` across all 7 palettes (ordered stable slots: Coral/Red, Amber/Orange, Lime/Yellow-Green, Teal/Green, Sky/Cyan, Indigo/Blue, Violet, Rose/Pink — contrast-tuned separately for dark & light themes!).
   - `Theme::worktree_accent(slot: u64, child_step: u8, policy: &WorktreeColorPolicy) -> Style`:
     - When `!policy.color_heuristic` → resolves `policy.monochrome_role` via `Theme::color`.
     - When `policy.color_heuristic` → maps `slot % 8` to `palette.rainbow()`, applies bounded OKLCH lightness/chroma stepping for `child_step > 0` (lighter on dark themes, darker on light themes, sRGB gamut-clamped for legibility), projects T3 → RGB, T2 → xterm cube, T1 → explicit light/dark-aware ANSI slot table, T0 → `Color::Reset`.
3. **Semantic Glyphs (`Glyphs::{rich, ascii}`):**
   - Add `vibe_folder` (`"◧"` / `"V"`), `wt_stripe` (`"▎"` / `"|"`), `wt_branch` (`"⎇"` / `"Y"`), `wt_primary` (`"★"` / `"*"`). Every Tier 0 glyph MUST satisfy `is_ascii()`.

---

## B3 — Bounded `DirMetaCache` & Two-Phase Non-Blocking `AsyncDirProber`

1. **Harden `FamilyStore::read()` (`crates/vibe-wt/src/family/store.rs`):** enforce a bounded no-follow regular-file read cap (**1 MiB + 1**, rejecting oversized/special/symlink files cleanly) while keeping it lock-free on reads.
2. **Shared Advisory Cache (`workspace_tui/tui_store/dir_meta_cache.rs`):**
   - Persisted atomically (`0600`) at `<settings>/tui/dir_meta_cache.json`, schema v1, capped at **1,024 entries AND 2 MiB**, LRU eviction, corrupt/unwritable cache degrades cleanly to empty without crashing or affecting authoritative state.
   - Stores `path`, `vibe_coord`, `vibe_kind`, `git_common_dir`, `family_id`, `parent_family_id`, `worktree_branch`, `is_primary_worktree`, `rainbow_slot`, `wt_slot`, `dirty_summary`, `ahead_behind`, `lock_holder_count`, `probed_at_unix_ms`, `dir_mtime_ms`.
3. **Two-Phase Non-Blocking `AsyncDirProber`:**
   - **Zero blocking I/O or Git calls in `draw()` or `handle()`!** Directory listing, Phase A, and Phase B run on bounded background workers (2 workers, bounded 64-item request/result queues) with `(pane_id, generation)` cancellation tokens; `AppEvent::Tick` drains up to 16 updates per tick, discarding obsolete generations.
   - **Phase A (pure FS, ZERO Git subprocesses, ZERO locks):**
     - `vibe.toml`: no-follow regular read capped at `64 KiB + 1`; narrow TOML parse of `[project]` / `[package]` `group` + `name` from the same table.
     - `.git`: no-follow check (dir vs `4 KiB + 1` single-line `gitdir:` file → resolve relative against checkout, `commondir` relative against admin, `HEAD` `ref: refs/heads/<branch>` or detached OID); verify linked worktree topology; call hardened `FamilyStore::new(common).read()` once per common-dir snapshot to attach exact `family_id`, `parent_family_id`, `rainbow_slot` (live `HEAD` overrides stale stored branch!).
   - **Phase B (lazy background Git status):** local non-interactive `git --no-optional-locks -c core.fsmonitor=false status --porcelain=v2 --branch -z` with timeout/output caps, patching only Phase B fields of the matching Phase A identity.

---

## B4 — Encapsulated `FileManagerWidget` (`SinglePane` + `DualPane` MC), `[3] Files`, `[2] Worktrees` Bridge & `vibe files` CLI

1. **Strict Encapsulation (`workspace_tui/file_manager/` — every file `< 450` lines):**
   - `FileManagerWidget` owns ZERO `WorkspaceApp` / `Screen` / global cwd / terminal-lifecycle references!
   - Supports `FileManagerMode::{SinglePane, DualPane}` and emits pure `FileManagerAction` intents (`OpenProjectInTree`, `JumpToWorktree`, `OpenInDualFiles`, `LaunchAgentHere`, `RunExternalEditor`, `RequestFsOp`, `Notify`).
2. **MC Ergonomics & Safe Operations:**
   - Navigation: `Tab` switch pane (`DualPane`), `Enter` enter dir / preview file, `Backspace` up, `Space`/`Ins` toggle mark, `Ctrl+U` swap panes, `Alt+I` sync opposite pane, `/` live filter, `.` toggle hidden, `~` home, `=` open verified family parent (else primary) worktree in opposite pane, mouse `HitMap` clicks/double-click/scroll.
   - Cross-links: `o` (`щ`) → `OpenProjectInTree` on Vibe dir; `w` (`ц`) → `JumpToWorktree` for current worktree/repo; `a` (`ф`) → `LaunchAgentHere` (runs via generalized `ForegroundRequest::Agent` between `run_tui` sessions!).
   - `F3` bounded async viewer (`64 KiB + 1` cap, NUL/binary detection, ANSI/control stripping, scrollable, `Esc` back to exact row).
   - `F4` external editor (`$VISUAL` then `$EDITOR`, executable + argv, NO shell interpolation, takes precedence over global `F4` on `Screen::Files`, runs via `ForegroundRequest::Editor` cleanly between `run_tui` sessions!).
   - `F5` copy: reject self/descendant/overlapping targets, default no-clobber (existing dir = conflict, no implicit merge), stage into private sibling on destination volume via `vibe-reflink` `LinkMode::Auto` (no overwrite, preserve symlinks verbatim, reject FIFO/device), publish no-replace, report `CoW ✓` (`CoW OK` on ASCII) only on confirmed reflink/native clone counts!
   - `F6` move/rename: same-volume no-replace rename (refusing `EXDEV` cleanly in Cycle B), enforcing the exact same worktree/admin guard as `F8`!
   - `F7` mkdir: validate one single native path component, exclusive create under pinned parent!
   - `F8` delete: bound to `DangerModal` (`deny`/`Esc` default), revalidating at execution against **fresh read-only Git inventory + descendant `.git`/admin scan** (NEVER trusting `DirMetaCache` alone!); refuses registered worktrees (primary, linked, unmanaged, locked/prunable), their ancestors, nested independent repos, and `.git`/common admin dirs (directing to `vwt remove`); unlinks symlinks/junctions as leaf entries without recursing into targets!
3. **Bridge `[2] Worktrees` & `vibe files` CLI:**
   - `workspace_tui/worktrees/mod.rs`: clean functional list bridge loading `RepoContext::list_worktrees` off-thread, overlaying Phase A `DirMetaCache` rainbow colors & Vibe badges, supporting `Enter → Tree`, `a → Agent`, `F → DualPane Files`, ready for Cycle C's List/Bricks/Treemap + embedded `SinglePane`!
   - `Command::Files(FilesArgs)` in `cli/command.rs` + 1-line arm in `main.rs` (`594` lines < 600!), interactive guard in `command_progress.rs`, `mcp_inventory_tests.rs` `InteractiveTuiOrShell` rule, supporting `vibe files [+zen|+full|+simple|--default-mode <m>] [left] [right]` even outside a Vibe/Git repo!
