# Acceptance Criteria — `vwt-parity-polish-v2-2026-12` (`chg-6fb61dbacd4f94095e4fed7632432296`)

1. **Group A Polish & VibeSDD UX (A1–A6):**
   - `vibe install` / `vibe reinstall --force` accept `--link-mode <auto|reflink|hardlink|copy|symlink>` and hydrate eligible immutable versioned slots via per-disk CAS without modifying `storage.toml` schema or weakening `vibe-install` `fs-guard`.
   - `vibe-reflink` attempts APFS directory `clonefile(2)` before `WalkDir`, exports `is_symlink_or_junction` (migrated across `vibe-reflink`, `vibe-wt`, `vibe-workspace`, `vibe-cli`), and provides zero-crate parallel `link_tree_with` with background I/O priority and live `ProgressSink`.
   - `vibe wt init` / `switch --create` hydrate matching packages per-slot from typed `vibe.lock` without discarding 19/20 unchanged slots.
   - `vwt --help` and all subcommand `--help` outputs contain zero Rustdoc code fences (`CommandFactory` regression test).
   - All 5 VibeSDD UX fixes pass (`workflow diagnose` compact human + `workflow list`, `units` partial-read + `file:line` stderr diagnostics, `change op add-doc/drop` + `change check` `--parent`/`fold-would-reformat`/placeholder gate, `cargo xtask specmap --check --with-change <ID>`, short global `-h` + `[open]`/`[closed]` `change list` + `already closed` `process status`).
2. **Group B Worktrunk Parity & Beyond (B2–B9, B11–B13; Nushell skipped):**
   - `vibe-wt` builds & passes tests under BOTH default workstation features (`tui`, `jinja`, `forge-http`) AND `--no-default-features` lean mode while keeping zero `vibe-*` deps other than `vibe-reflink` and `specmark`.
   - Unified `--plain` (hidden alias `--simple`, `VWT_PLAIN=1`) disables all ANSI/spinners/TUI/prompts cleanly across `vwt` and `vibe wt`; rich mode matches `PROP-060`.
   - `vwt shell install|uninstall` supports Bash, Zsh, Fish, PowerShell with mandatory preview diff + explicit interactive `[y/N]` or `--apply`/`--yes`, plus dynamic `vwt internal complete`.
   - Sandboxed `minijinja =3.1.0` (`UndefinedBehavior::Strict`, fuel/depth/output caps) coexists cleanly with fast native tokens and `vwt eval`.
   - Detached background `run-pipeline` persists `<common>/vwt/hooks/runs/<id>/status.json` with digest verification, rotating logs, and owned Unix PGID / Windows Job Object `hooks cancel`.
   - Cross-OS `ratatui` fuzzy-picker opens non-blocking on bare `vwt switch` (4 preview tabs + quick keys) and refuses non-TTY/`--plain` cleanly.
   - 5 forges (`GitHub`, `GitLab`, native REST **`GitVerse` `api.gitverse.ru` `/pulls/{N}`**, `Gitea`, `Azure`) resolve `pr:N`/`mr:N`/URLs & CI; embedded `vibe wt` injects `vibe-net` corporate transport; canary tests prove zero token leakage.
   - Lock-free 256×8×8 atomic caches (16,384-file cap), progressive TTY `vwt list` with Stall/Progress Explainer Banner & scale filters, and strictly cache-only `vwt statusline` (0 git spawns on miss) pass 1,500-row stress tests.
   - Deleted-CWD `recover` emits `VWT_DIRECTIVE_CD_FILE` and stops mutating commands safely.
   - Atomic `step diff/rebase/squash/push/publish` create exclusive `refs/vwt/backup/...` refs with `--dry-run`, `--json`, `--plain`, zero LLM.
   - `lock_guard`, journaled in-place `step promote` (zero dir move, leaves `.idea/` & `target/` untouched), same+cross-device verified `step relocate`, deferred `--reap` / `vwt trash status|empty`, and explicit identity-verified `--kill-holders` pass fault-injection tests.
3. **Host & Cross-OS Verification:**
   - Zero new `conform` findings (≤ 151), zero `fs-guard` regressions, `mcp_inventory_tests` green, strict `cargo xtask specmap --check` green post-fold.
   - Live native builds & test suites green on Linux (`x86_64`), Windows (`ssh base` NTFS), macOS Intel (`ssh flash` APFS), and macOS ARM64 (`ssh wmac` APFS).
