# Mode 2 Plan (Post-Gate F Revised) — Cycle C: `vibe-tree-worktrees-2026-12`

- **Campaign:** `vibe-tree-worktrees-2026-12`
- **VibeSDD Change:** `chg-80beaad62bf289deeaed23132d389f30`
- **Frozen Contract:** [CONTRACT.md](CONTRACT.md)
- **Triage:** [audit/TRIAGE.md](audit/TRIAGE.md)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 9 blockers resolved below)
- **Baseline Pin:** `ba17eab3f60741dcac4631da0853fc7143792301` (`WTW-00`)

## Execution DAG (100% Green Package/All-Target Compilation per Wave, Full Workspace Check at Closeout, Strict `< 600` / `< 450` Line Budgets)

```text
Wave 0 (Coordinator): WTW-00 (PROP-074 #WORKTREE-TUI-WORKTREES anchor — accepted ba17eab3f)
    │
    ▼
Wave 1: WTW-01 (Foundation: durable WorktreePrefs + L1 writer + [7] Prefs controls & form/control.rs TreemapMetric::OPTIONS; typed ProbeOwner 0..3 + coherent WorktreeInventorySnapshot with local WorktreeSnapshotRow & single bounded lock-free FamilyStore::read() shared with Phase A; DirMetaCache::iter/peek; FileManagerWidget::with_probe_owner/is_busy/retarget_left/retarget_dual; shared worktree_identity.rs)
    │
    ▼
Wave 2: WTW-02 (Dual-pane [2] Worktrees: immutable FamilyInventory, view-local zoom-recoloring accent.rs, List/Tree + Flat Brick Grid + Squarified Treemap Mosaic with drill-down/climb-up/overflow, embedded right-pane FileManagerWidget(SinglePane) on ProbeOwner::EmbeddedLeft, F verified parent/primary compare, live toolbar <-> [7] Prefs bidirectional sync, EN/RU input + modal/paste/mouse/F4/F8 isolation + receiver-preserving Files retarget)
    │
    ▼
Wave 3: WTW-03 (Guarded Worktree Lifecycle Actions across List/Bricks/Treemap: immutable WorktreeTargetRef, n create/child + dirty transfer/--no-stash + narrow pub(crate) host child hydration/finalization wrapper in wt/mod.rs, m parent-default merge + expected_target_oid, d leaf/non-leaf reparent/recursive DangerModal with full vibe-wt 6-gate preservation, PendingAction::Worktree off-thread TaskRunner, bidirectional active-root/process-cwd/hidden-Files/busy interlock & recovery)
    │
    ▼
Wave 4: WTW-04 (Cross-Tab Navigation — browse mode: F1 Search Everywhere WT + DIR + Alt+Enter project switch + Worktrees quick actions; clickable rainbow active-worktree badge in chrome.rs + Alt+W + Option<TreeOrigin> <- [2] Worktrees return breadcrumb; [4] Repos side-index real version_dirs local path & [6] Contribute Outcome/worktree badges + Files/Worktrees jumps; stale explicit FocusWorktree warning; search & torrent test migrations)
    │
    ▼
Wave 5: WTW-05 (+wtui Zen Selection Mode: WorktreeMods optional +simple/+full/+zen on +wtui, read-only resolve_ui_mode precedence, Purpose::SelectWorktree inspection-only run_worktree_selector with centralized dispatch allowlist across Jobs/Foreground/Files/quick_actions/mouse/Prefs returning Result<Option<PathBuf>> after clean terminal/Kitty teardown, wt/agent.rs donor revalidation + unchanged WorktreeLease & PROP-076 launch, cli_wt_agent_lifecycle + PTY selector witnesses)
    │
    ▼
Wave 6 (Coordinator): WTW-06 (cargo build --bin vibe --bin vwt, promote PROP-074 #WORKTREE-TUI-WORKTREES to impl/done, specmap, vibe check, cargo check --workspace, full vibe-wt + full vibe-cli suites, bare-Tree 5 goldens byte-identical with UPDATE_GOLDENS unset, Windows GNU cross-check, fs-guard 0 stale, conform 0 new, live CLI/PTY verification, VERIFICATION-REPORT.md)
```

## Entry Registry (Wave-Specific `wtw1_`..`wtw5_` Witnesses + All-Targets Compile + `main.rs`/Goldens Diff + Line-Budget + `fs-guard` 0-Stale + `conform` 0-New)

| Entry | Wave | Depends On | Write Area | Bounded Witness + Structural Gates | State |
|---|---|---|---|---|---|
| `WTW-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/changes/chg-80beaad62bf289deeaed23132d389f30/**` | `target/debug/vibe check` | `accepted ba17eab3f` |
| [WTW-01](entries/WTW-01.md) | 1 | `WTW-00` | `tree/tui/settings/{ui_prefs.rs,tests.rs}`, `prefs/tui/{settings.rs,form/control.rs}`, `workspace_tui/dir_prober/{mod.rs,phase_a.rs,worktree_inventory.rs,tests.rs}`, `workspace_tui/tui_store/dir_meta_cache.rs`, `workspace_tui/file_manager/{mod.rs,pane.rs}`, `workspace_tui/{files_bridge.rs,worktree_identity.rs,worktrees/mod.rs,mod.rs}` | `wtw1_` + `tree::tui::settings` + `prefs::tui` + `workspace_tui` + `env -u UPDATE_GOLDENS` `tree::tui::snapshot` + `vibe-wt` (both) & `vibe-cli --all-targets` check + `main.rs`/goldens diff + line-budget + `fs-guard` 0 stale + `conform` 0 new | `accepted 4106f12d4` |
| [WTW-02](entries/WTW-02.md) | 2 | `WTW-01` | `workspace_tui/worktrees/{mod,inventory,probe,accent,list,bricks,squarify,treemap,embedded,prefs,render,input,tests_views,tests_embedded}.rs`, `workspace_tui/{mod.rs,shell.rs,mouse.rs,navigation.rs,files_bridge.rs,settings_screen.rs}`, `workspace_tui/file_manager/{input.rs,render.rs}` | `wtw2_` + `workspace_tui` + `env -u UPDATE_GOLDENS` `tree::tui::snapshot` + `prefs::tui` + `vibe-wt` (both) & `vibe-cli --all-targets` check + `main.rs`/goldens diff + line-budget + `fs-guard` 0 stale + `conform` 0 new | `accepted 098d475d9` |
| [WTW-03](entries/WTW-03.md) | 3 | `WTW-02` | `commands/wt/mod.rs`, `workspace_tui/worktrees/{actions,dialogs,executor,recovery,tests_actions}.rs`, `workspace_tui/worktrees/{mod,input,render}.rs`, `workspace_tui/{mod.rs,jobs.rs,task_runner.rs,shell.rs,navigation.rs,files_bridge.rs}` | `wtw3_` + `workspace_tui` + `cli_wt_family` + `cli_wt_files` + `vibe-wt` (both) & `vibe-cli --all-targets` check + `main.rs`/goldens diff + line-budget + `fs-guard` 0 stale + `conform` 0 new | `accepted 6783e373b` |
| [WTW-04](entries/WTW-04.md) | 4 | `WTW-03` | `workspace_tui/{search_worktrees.rs,search_everywhere.rs,search_everywhere_tests.rs,search_providers.rs,search_render.rs,search_render_tests.rs,omni.rs,quick_actions.rs,chrome.rs,runtime_project.rs,help_modal.rs,mod.rs,shell.rs,mouse.rs,navigation.rs,worktrees/{mod,probe}.rs,tg/torrent_tests.rs}`, `workspace_tui/repos/{local_jump.rs,data.rs,project_jump.rs,package_card.rs,package_card_render.rs,repo_card_render.rs,render.rs,profile_flow.rs,mod.rs}`, `workspace_tui/{contrib_bridge.rs,contrib/{mod.rs,input.rs,render.rs}}`, `workspace_tui/tests_cross_nav.rs` | `wtw4_` + `workspace_tui` + `env -u UPDATE_GOLDENS` `tree::tui::snapshot` + `vibe-wt` (both) & `vibe-cli --all-targets` check + `main.rs`/goldens diff + line-budget + `fs-guard` 0 stale + `conform` 0 new | `accepted e7dc00cd6` |
| [WTW-05](entries/WTW-05.md) | 5 | `WTW-04` | `commands/agent/launch/worktree_mods.rs`, `commands/files.rs`, `commands/wt/agent.rs`, `workspace_tui/{worktree_selector.rs,mod.rs,shell.rs,navigation.rs,omni.rs,quick_actions.rs,jobs.rs,mouse.rs,settings_screen.rs,files_bridge.rs,worktrees/{mod,input,render,treemap,prefs}.rs}`, `crates/vibe-cli/tests/cli_wt_agent_lifecycle.rs`, `crates/vibe-cli/tests/cli_wt_selector.rs` | `wtw5_` + `cli_wt_selector` + `workspace_tui` + `mcp_inventory` + `cli_wt_agent*`/`family`/`files` + `vibe-wt` (both) & `vibe-cli --all-targets` check + `main.rs`/goldens diff + line-budget + `fs-guard` 0 stale + `conform` 0 new | `accepted 0303e9c03` |
| [WTW-06](entries/WTW-06.md) | 6 | `WTW-05` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `specmap.json`, `campaigns/vibe-tree-worktrees-2026-12/VERIFICATION-REPORT.md` | `cargo build --bin vibe --bin vwt`, `specmap`, `vibe check`, `cargo check --workspace`, full `vibe-wt` (both) & full `vibe-cli` suites, `env -u UPDATE_GOLDENS` 5 bare-Tree goldens + byte diff, Windows GNU cross-check, `fs-guard` 0 stale, `conform` 0 new, live CLI/PTY checks | `accepted` |
