##subagent-quiet-clause

# Entry VWT2-09 — Cross-OS `ratatui` Fuzzy-Picker (B7) + Wire `COPY_POOL` & Forges into `hydrate`/`switch`

**Wave:** W3 (depends on W1 `VWT2-01`, `VWT2-03` & W2 `VWT2-06`, `VWT2-07`)  
**Branch:** `vwt2/VWT2-09`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/picker/**`
- `crates/vibe-wt/src/ops_switch.rs`, `crates/vibe-wt/src/ops_switch/**`
- `crates/vibe-wt/src/hydrate.rs`
- `crates/vibe-wt/src/ops_inspect.rs`
- Unit/integration tests under `crates/vibe-wt/tests/picker_and_switch.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 B6/B7/B8)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-2-vwt-ux-features.md` (§B7)
3. `crates/vibe-wt/src/{ops_switch.rs,ops_switch/**,hydrate.rs,ops_inspect.rs,cache/**,forge/**,list/**,display/**,env.rs}`
4. `crates/vibe-reflink/src/lib.rs` (`link_tree_with`, `TreeRun`, `ProgressSink`)

## Deliverables
1. **B7 — Cross-Platform Interactive Fuzzy-Picker (`crates/vibe-wt/src/picker/{mod,model,fuzzy,collector,preview,render}.rs`):**
   - Feature-gated behind `#[cfg(feature = "tui")]` using already-locked `ratatui-core`, `ratatui-widgets`, `ratatui-crossterm` (native Linux, macOS, AND Windows Terminal; crisp `FeatureUnavailable` error when `--no-default-features`).
   - Refuses raw mode BEFORE entering terminal mode if non-TTY, `--plain`, or `--json` (returns actionable diagnostic showing `vwt list --json` and `vwt switch <branch>`). RAII guard restores terminal cleanly on exit/error/panic.
   - Instant non-blocking skeleton draw (cached/porcelain inventory), bounded 2–8 worker background enrichment prioritized by visible viewport, coalesced ~30 Hz redraws, in-crate case-folded subsequence fuzzy scorer (prefix/boundary/contiguous bonuses over branch, path, slot, PR, status tokens).
   - 4 preview tabs (`1`–`4` in nav focus, `Tab`/`Shift-Tab` cycle):
     - `[1] Overview` (branch, path, slot/port, link mode, dirty/integration, hook status, CI badge, cached disk snapshot + age)
     - `[2] Diff` (selected-only bounded stat + excerpt, no external diff/textconv, sanitized terminal escapes)
     - `[3] Log` (bounded commit graph relative to base)
     - `[4] Locks` (consumes a clean `LocksPreviewSummary { coverage, blockers, weak_markers, remediation }` DTO via an injected read-only callback `&dyn Fn(&Path) -> LocksPreviewSummary` so `VWT2-09` compiles 100% independently of `VWT2-08` in W3 and tests populated/partial/unavailable states with fakes; `VWT2-10` injects `lock_guard` in W4a; `unknown ≠ clear`!)
   - Quick actions: `Enter` → `PickerOutcome::Switch(target)`, `Ctrl-N` → validated create confirmation (`PickerOutcome::Create(name)`), `Ctrl-X` → mark + confirm safe removal (`PickerOutcome::Remove(target)`), `Ctrl-E` → `PickerOutcome::ExecAgent(target)` (when host capability is injected; standalone shows copyable `vibe wt exec` hint!), `Esc`/`q` → `PickerOutcome::Cancelled`.
   - Headless buffer-render tests exercising fuzzy ranking, 4 preview tabs, 1,500-row virtual viewport scrolling, and non-TTY refusal!
2. **Wire B6 (`link_tree_with` + `ProgressSink`) into `hydrate.rs`:**
   - Route `copy-ignored` / worktree hydration tree copies through `vibe_reflink::link_tree_with` with bounded concurrency, background I/O priority, and live `DisplayPolicy` progress callback (reporting reflinked vs hardlinked vs parallel-copied files & bytes, and honest `OpaqueSubtrees` APFS dir clone telemetry).
3. **Wire B8 (`ForgeProvider`) into `ops_switch.rs`:**
   - Recognize `pr:<N>`, `mr:<N>`, and forge web URLs (GitHub `/pull/N`, GitLab `/-/merge_requests/N`, **GitVerse `/pulls/N`**, Gitea `/pulls/N`, Azure `/pullrequest/N`) inside `switch` / `switch --create`.
   - Resolve via injected `HttpTransport` + `ForgeProvider`, execute safe `FetchCandidate` plan (`refs/pull/N/head` or validated `head.repo.clone_url` + OID verification), allocate slot, hydrate, and respect `--offline` cleanly!

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; zero `std::env::var` outside `env.rs`; include `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");` at the top of every new `crates/vibe-wt/src/**/*.rs` file so `specmap` finds zero orphans!
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-09` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
