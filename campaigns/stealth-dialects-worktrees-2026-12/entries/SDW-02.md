# Entry SDW-02 — Target-Anchored Requirements (`vibe-requirements`) and Mirror Checks (`vibe-check`)

**Wave:** 2 (branch `sdw/SDW-02`)
**Depends on:** `SDW-01` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`

## Allowed Write Area
- `crates/vibe-requirements/src/change/model/dialect.rs`
- `crates/vibe-requirements/src/change/fold/dialect.rs`
- `crates/vibe-requirements/src/change/fold/dialect_apply.rs`
- `crates/vibe-requirements/src/change/pin_dialect.rs`
- `crates/vibe-requirements/src/change/close.rs`
- `crates/vibe-requirements/src/change/review/git_base/historical_dialect.rs`
- `crates/vibe-requirements/src/process/candidates.rs`
- `crates/vibe-requirements/src/change/overlay_target_cases.rs` *(new unit test module)*
- `crates/vibe-requirements/src/change/mod.rs` *(wire test module if needed)*
- `crates/vibe-check/src/checks/lowered_mirror.rs`
- `crates/vibe-check/src/checks/lowered_mirror/tests.rs`
- `crates/vibe-check/src/lib.rs` *(561 lines — add thin `check_project_with_target` wrapper preserving existing `check_project` and `Check::run` trait unchanged!)*
- `crates/vibe-check/src/checks/mod.rs` *(only if forwarding `bound_target`)*

## Required Deliverables
1. **`DialectSourceRead` anchor & root resolution (`crates/vibe-requirements/src/change/model/dialect.rs`):**
   - Add `pub anchor: SourceAnchor` and `pub source_root: PathBuf` to `DialectSourceRead`.
   - When `row.anchor() == SourceAnchor::Project`, `source_root = selected.selected_root.clone()`.
   - When `row.anchor() == SourceAnchor::Target`, require `selected.bound_target.as_ref()` (refuse cleanly with actionable error if absent!), verify disjointness from `selected.selected_root`, and capture via `capture_dialect_tree_anchored`.
   - Recapture inside `read_dialect_changes` / `dialect_apply` MUST reuse `source_read.source_root`.
2. **Target-anchored writes (`pin_dialect.rs`, `dialect_apply.rs`, `close.rs`):**
   - `pin_dialect.rs`: add `pub source_root: PathBuf` to the returned `DialectPins` struct (preserving `plan_dialect_pins` signature!) so CLI `vibe change pin` writes pins inside `pins.source_root` (target checkout for Overlay Stealth, vibe project root for Isolated Stealth).
   - `dialect_apply.rs` & `close.rs`: open `Project::open(&source_read.source_root)` for authored spec/closure/archive writes (NEVER writing Overlay OpenSpec changes into `selected.selected_root`, and NEVER redirecting native VibeSDD closures away from `selected.selected_root`!).
   - Harden archive directory creation & rename in `dialect_apply.rs`: verify no-follow ancestry through SafeFS (`ensure_no_follow_walk` on archive parent and source change path) before creating `changes/archive` and moving the change directory!
3. **Process candidates & historical review (`process/candidates.rs`, `historical_dialect.rs`):**
   - `process/candidates.rs`: resolve OpenSpec `changes/<name>` and SpecKit `specs/<name>` against `source_root` (respecting `SourceAnchor::Target`).
   - `historical_dialect.rs`: for `SourceAnchor::Target`, historical target Git commits intentionally have no `vibe.toml`; return an explicit unavailable/target-anchored historical status instead of fabricating a verified base or failing with an opaque missing-manifest crash.
4. **Target-anchored mirror verification (`crates/vibe-check/src/checks/lowered_mirror.rs`):**
   - Thread `bound_target: Option<&Path>` through the mirror check:
     - `SourceAnchor::Project` → compares `<node_root>/<dir>` against `<node_root>/vibevm/vibespecs/<mount>` (100% unchanged).
     - `SourceAnchor::Target` → requires `Some(target)` (diagnostic error if absent), compares `<target>/<dir>` against `<node_root>/.vibe/mirrors/<checkout_key(target)>/<mount>`!
   - Expose a clean entry function (or optional parameter on `check_project_with_target`) so existing `vibe-check` callers keep compiling unchanged while CLI `vibe check` can pass `bound_target`.

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on all modified/created files; every file `< 600` physical lines.
2. Focused new tests:
   - `overlay_pin_apply_close_write_only_selected_target` (OpenSpec change in `wt-a` pinned, folded, archived ONLY inside `wt-a`; `wt-b` and `<vibe_root>` untouched!)
   - `overlay_target_anchor_refuses_without_bound_target`
   - `overlay_history_reports_explicit_unavailable_provenance`
   - `lowered_mirror_checks_per_worktree_target_mirror` (two worktrees `wt-a` and `wt-b`, each with distinct OpenSpec content, verified independently!)
3. `TMPDIR=/tmp cargo test --locked -p vibe-requirements change::`
4. `TMPDIR=/tmp cargo test --locked -p vibe-check checks::lowered_mirror::`
5. `cargo check --locked --workspace --all-targets`
6. `cargo xtask fs-guard check` (`0 stale`) and `cargo xtask conform check` (`0 new`).
7. Commit locally on `sdw/SDW-02` (zero AI attribution, NO `git push`).
