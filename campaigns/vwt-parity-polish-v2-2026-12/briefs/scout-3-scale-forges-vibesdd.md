##subagent-quiet-clause

# Mode 1 Read-Only Audit — Scout 3: Scale/Caches/CI/Forges (incl. GitVerse), IDE-Safe `promote/relocate/--reap`, & 5 VibeSDD UX Fixes

**Role:** Mode 1 Read-Only Codebase & Reference Scout (DO NOT edit any tracked source file; DO NOT run `git commit`; keep your worktree clean).  
**Output file:** Write your complete Markdown audit report to `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-3-scale-forges-vibesdd.md`, then finish with `orca orchestration worker-done` containing a concise executive summary.

## Context & Files to Read

Read ONLY these files (do not read the full 145k boot lane):
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/VISION.md`
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/SCOPE.md`
3. `/home/olegchir/temp/VIBESDD.md` (the 19 candid observations + 5 UX fixes list!)
4. Worktrunk reference under `/home/olegchir/.gemini/antigravity-cli/brain/a33b0468-3d65-43f9-8657-c62bbc69fc7d/scratch/worktrunk-ref/src/` — specifically:
   - `commands/list/**` (progressive TTY, 8 disk SHA caches, columns, CI, statusline)
   - `git/ci/**` & PR/MR resolution (`pr:N`, `mr:N`, GitHub/GitLab)
   - `commands/step_promote.rs`, `commands/step_relocate.rs` (or `relocate`), `commands/remove/**` (`--reap` / background removal)
5. Host VibeSDD files for Group A6:
   - `crates/vibe-workflow/src/` & `crates/vibe-cli/src/commands/workflow/` (`diagnose` 149 KB `import_preview`, missing `list`)
   - `crates/vibe-requirements/src/` & `crates/vibe-cli/src/commands/units.rs` (`authored-source-invalid` diagnostic & partial-doc retention)
   - `crates/vibe-cli/src/commands/change/` & `crates/vibe-cli/src/cli/` (`change op`, `change check`, `change list`, `process status`, global options help lines)
   - `xtask/src/specmap.rs` (and `crates/vibe-cli/src/commands/specmap.rs`) for recognizing open change `delta.toml` anchors
6. `crates/vibe-wt/src/{ops_list.rs,ops_inspect.rs,ops_remove.rs,ops_trash.rs,git.rs,env.rs}`

## Exact Questions to Answer (cite exact `file:line` for every claim!)

1. **B9 — Progressive TTY `list`, 8 Disk SHA Caches, CI Column, `statusline` & 1,500-Worktree / 100 GB Scale:**
   - Catalog all 8 disk SHA caches in Worktrunk (keys, invalidation, disk layout, concurrency safety) and design our atomic lock-free cache layout under `<git-common-dir>/vwt/cache/` with TTL + LRU cap (so 1,500 worktrees never produce 100k stale cache files).
   - Trace how Worktrunk renders progressive TTY rows without flicker and design our **Stall/Progress Explainer Banner** + `--limit`, `--sort`, `--stale`, `--disk` scale controls.
   - Audit `statusline` formatting & sub-20ms cache-only read contract.
2. **B8 — Forge PR/MR Shortcuts (`pr:N`, `mr:N`, URLs) + GitVerse (`api.gitverse.ru`):**
   - Note verified GitVerse REST API facts from Phase 0:
     - Base URL: `https://api.gitverse.ru` (plus configurable self-hosted `api_url`).
     - Headers: `Authorization: Bearer <GITVERSE_TOKEN>`, `Accept: application/vnd.gitverse.object+json;version=1` (and `version=latest` for Actions/Workflows).
     - Web URL: `https://gitverse.ru/{owner}/{repo}/pulls/{number}` (plural `/pulls/`!).
     - Endpoints: `GET /repos/{owner}/{repo}/pulls/{number}`, `GET /repos/{owner}/{repo}/pulls`, `GET /repos/{owner}/{repo}/actions/workflows/{workflow}/runs`.
   - Design the exact `ForgeProvider` abstraction covering GitHub (`gh` + REST), GitLab (`glab` + REST), **GitVerse** (native REST via already-locked `reqwest` blocking), Gitea/Forgejo (`tea` + REST), and Azure DevOps (`az`).
   - Check `reqwest` dependency implications for standalone `vibe-wt` (should HTTP/forge be default-on or feature-gated? What about proxy/corporate TLS via `rustls-tls-native-roots` already in workspace `Cargo.toml`?).
3. **B13 — Production-Grade `step promote`, `step relocate`, and `remove --reap` Surviving IntelliJ IDEA, Orca, VS Code & `rust-analyzer`:**
   - Audit Worktrunk's experimental `promote`, `relocate`, and `--reap` implementations and list EVERY way they break under IntelliJ IDEA (`.idea/`, VFS, Gradle), Orca workspaces, VS Code / `rust-analyzer`, and Windows file locking.
   - Design our concrete `lock_guard` / Active-Holder Preflight Inspector (Linux `/proc/*/cwd`, macOS `lsof` best-effort, Windows Restart Manager `RmGetList` via `windows-sys` + `.git/index.lock` / `target/.cargo-lock` / `.idea/` / Orca markers), two-phase journaled `promote` (zero dir move!), safe `relocate`, and detached low-I/O-priority trash reaper (`--reap` + `vwt trash status|empty`).
4. **A6 — Exact Root Causes & Surgical Fix Map for All 5 VibeSDD UX Fixes:**
   - For each of the 5 fixes in `/home/olegchir/temp/VIBESDD.md`:
     1. `vibe workflow diagnose` compact default + `--include-import-preview` + `vibe workflow list`
     2. `vibe units` human diagnostics (`file:line`) + retain valid docs when 1 doc fails
     3. `vibe change op add-doc` / `drop`, `--parent` + `fold-would-reformat` validation in `change check`, placeholder stub detection in `non-empty-artifact`
     4. `cargo xtask specmap --check` open-change `delta.toml` anchor recognition (`--with-change` / `pending-fold`)
     5. `vibe-cli` concise 1-line global option docs (`-h`), `[open]`/`[closed]` in `vibe change list`, honest `already closed` in `vibe process status`
   - Cite exact `file:line`, MCP inventory test impacts (`mcp_inventory_tests.rs`), and backwards-compatibility invariants for `--json` consumers!
