##subagent-quiet-clause
Do NOT read the repository's 145k boot lane (`STATIC.xml`, `INDEX.md`, `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`). Read ONLY the files explicitly named in this packet.

### Standing Rules to Read First
1. `vibevm/vibepacks/org.vibevm.sdd/bounded/v1.0.16/rules/worker.md`
2. `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.16/vibevm/vibespecs/boot/05-flow-git-practices.xml` (zero AI attribution in commits/comments — never include `Co-authored-by`; Conventional Commits; `< 600` physical lines on every touched `.rs` file; never run `git push`).

### Step 0 — Pin Your Worktree to Baseline `23cc5e649d8cb984c26f38eeecdb392bac09e54b`
Run immediately before reading or editing:
```bash
git fetch /data/git/vibevm 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git checkout -B sdu/SDU-01a 23cc5e649d8cb984c26f38eeecdb392bac09e54b
git status --short
```
(Require a clean working tree at `23cc5e649d8cb984c26f38eeecdb392bac09e54b`.)

### Task `SDU-01a` — `vibe change fold` + Public `vibe specmap [--check] [--with-change <ID>]` Across Native & Dialects

#### Allowed Read Paths
- `/data/git/vibevm/campaigns/sdd-vibe-do-2026-12/CONTRACT.md` (§1.1 and §1.2)
- `crates/vibe-cli/src/cli/{change.rs, change/write.rs, specmap.rs, mcp_inventory_tests.rs}`
- `crates/vibe-cli/src/commands/{change/mod.rs, change/apply.rs, specmap.rs}`
- `crates/vibe-cli/Cargo.toml`
- `crates/vibe-requirements/src/change/{evaluation.rs, mod.rs, model/documents.rs, model/dialect.rs, fold/plan.rs, fold/dialect.rs}`
- `crates/vibe-trace/src/docscan.rs`
- `crates/vibe-dialect/src/registry.rs`
- `xtask/src/specmap.rs`
- `vibevm/vibespecs/common/{PROP-080-overlay-operations-and-fold.xml, PROP-087*}` (for existing baseline `#[specmark::spec]` anchor citations ONLY — cite existing baseline anchors on any new `pub` items!)

#### Strictly Scoped Write Perimeter (DO NOT touch any file outside this list!)
- `crates/vibe-cli/src/cli/change.rs`
- `crates/vibe-cli/src/cli/change/write.rs`
- `crates/vibe-cli/src/cli/specmap.rs`
- `crates/vibe-cli/src/commands/change/mod.rs`
- `crates/vibe-cli/src/commands/change/apply.rs`
- `crates/vibe-cli/src/commands/specmap.rs`
- `crates/vibe-cli/src/commands/specmap/check.rs` (new child module so `specmap.rs` stays well below 600 lines)
- `crates/vibe-cli/tests/cli_fold_and_specmap_overlay.rs` (new integration test file)
- `crates/vibe-requirements/src/change/evaluation.rs`
- `xtask/src/specmap.rs`

#### Exact Requirements
1. **`vibe change fold` primary subcommand + `apply` visible alias:**
   - In `crates/vibe-cli/src/cli/change.rs`, replace `Apply(ChangeApplyArgs)` with:
     ```rust
     /// Fold a change into its documents; --plan-only prints the plan and writes nothing.
     #[command(visible_alias = "apply")]
     Fold(ChangeFoldArgs),
     ```
   - In `crates/vibe-cli/src/cli/change/write.rs`, rename `ChangeApplyArgs` -> `pub struct ChangeFoldArgs` and add `pub type ChangeApplyArgs = ChangeFoldArgs;`.
   - Update `crates/vibe-cli/src/commands/change/{mod.rs, apply.rs}` to dispatch `ChangeSubcommand::Fold(args)`. Do NOT alter JSON protocol names (`vibe-fold-plan/1`, `vibe-fold-result/1`), wire outcome strings (`"applied"`, `"apply"`), or `vibe-requirements` diagnostic `fix` strings.
2. **Extend `HeldEvaluation::anchor_delta()` (`crates/vibe-requirements/src/change/evaluation.rs`):**
   - Collect **both** non-void `Section.id` **and** non-void inline/block `Unit.fact` IDs (in `doc.preamble` and recursive `section.blocks`, including list items, skipping `*/void` statuses; see `taken_ids` in `model/documents.rs` for block walking, filtering out void tombstones!).
   - Native (`EvaluationSource::Native(model)`):
     - For `r.class == "add-doc"` with `r.outcome == OperationOutcome::Apply`, insert `format!("{}#root", r.target.trim_end_matches("#root"))` -> `r.id` into `new` (note `r.target` already begins with `spec://{coord}/` — do NOT double-prepend `spec://{coord}/`!).
     - Include new/replaced non-void section & inline fact IDs in `new` and removed/dropped IDs in `removed`.
   - Dialect (`EvaluationSource::Dialect { change, source }`):
     - Do NOT early-return empty! For `r` in `self.evaluation.plan.operations` with `r.outcome == OperationOutcome::Apply`, inspect `change.payload_of(&r.id)` and compare `self.evaluation.documents` vs `self.baseline` to populate `(new, removed)` under `spec://{source.coordinate}/{doc_key}#{id}` (including inline `Unit.fact` IDs).
   - Keep `0` raw `std::fs` calls in `crates/vibe-requirements` (`fs-guard` zero-violation law) and `< 600` lines in `evaluation.rs`!
3. **Public `vibe specmap [--check] [--with-change <CHANGE-ID>]` (`crates/vibe-cli/src/cli/specmap.rs`, `commands/specmap.rs`, `commands/specmap/check.rs`) & `xtask/src/specmap.rs`:**
   - Add `--check: bool` and `--with-change: Option<String>` (`#[arg(long, value_name = "CHANGE-ID", requires = "check")]`) to `SpecmapArgs`.
   - **Missing `specmap.toml` (`M1-D3`):** When `<root>/specmap.toml` does not exist, `vibe specmap`, `vibe specmap --check`, `vibe specmap --check --with-change <ID>`, and `cargo xtask specmap --check [--with-change <ID>]` all print a clear skip notice (`skipped: no specmap.toml`) and exit **`0`**.
   - **Without `--check` (`specmap.toml` exists):**
     - `[package]` root (`manifest.package.is_some()`): preserve existing `package.specmap.json` generation & all existing `specmap.rs` unit tests 100% intact!
     - `[project]` root (`manifest.project.is_some()`): build `let map = vibe_trace::docscan::host_map(&dir, &cfg);` and write `specmap_core::index::to_canonical_bytes(&map)` to `specmap_core::index::index_path(&dir)` (`<dir>/specmap.json`), printing a concise summary.
   - **With `--check [--with-change <ID>]` (`specmap.toml` exists, `[project]` or `[package]`):**
     1. Build `let map = vibe_trace::docscan::host_map(&dir, &cfg);`.
     2. Run `let orphans = specmap_core::ratchet::orphans(&dir, &map, &cfg);` — if `!orphans.is_empty()`, report them and fail (exit non-zero).
     3. When `with_change` is **`None`**: if `[project]` and `specmap_core::index::index_path(&dir).is_file()`, verify on-disk `specmap.json` byte-equality against `to_canonical_bytes(&map)`; if `[package]` and `<dir>/package.specmap.json` exists, verify carried-map byte-equality.
     4. When `with_change` is **`Some(id)`**: **skip** on-disk `specmap.json` / `package.specmap.json` byte-comparison (both in `vibe specmap` and in `xtask/src/specmap.rs`!), and compute `(new_anchors, removed_anchors)`:
        - Discover `selected = vibe_workspace::Workspace::discover_selected(&dir)?;` and `read = vibe_requirements::change::read_dialect_changes(&selected)?;`.
        - Match `vibe_requirements::change::resolve(&read, id)?`:
          - `Named::Native(_)` or `Named::Dialect(ch)` whose source has `vibe_dialect::patch_backend(&src.dialect, &src.edition).is_some()` (`openspec/2.2`): call `evaluate(&selected, id, None, &today)` (UTC `YYYY-MM-DD`); fail if any op has `freshness != Freshness::Fresh`, `plan.refused()`, any `Severity::Error` diagnostic, or (for native) `writable_preview != WritablePreview::CheckedOk`; extract `held.anchor_delta()`.
          - `Named::Dialect(ch)` whose source has `patch_backend.is_none()` (`speckit/1.4`): fail if `ch.diagnostics` has any `Severity::Error`; otherwise admit all non-void section + inline `Unit.fact` anchors from `src.lowered.documents` whose `doc.path` belongs to `ch.id` (`doc.path == ch.id || doc.path.starts_with(&format!("{}/", ch.id))`), minting `spec://{src.coordinate}/{ch.mount}/{doc.path}#{id}` (plus `spec://{src.coordinate}/{ch.mount}/{doc.path}#root`).
     5. **Own-namespace resolution gate (with nickname remap!):** Determine local `cfg.namespace` AND optional selected node coordinate `coord` (`<group>/<name>`). Treat any edge `e.uri` starting with `spec://{cfg.namespace}/` or `spec://{coord}/` as local jurisdiction, normalizing between `spec://{cfg.namespace}/<rest>` and `spec://{coord}/<rest>` when matching against `carried` (`map.specUnits`), `new_anchors`, and `removed_anchors`! Fail if `blockers > 0`.
   - Update `xtask/src/specmap.rs` identically so `cargo xtask specmap --check --with-change <ID>` skips `rust_ai_native_specmap::run_specmap` byte-compare when `change.is_some()` (still running `ratchet::orphans` + the 3-case resolve gate!) and accepts any native/dialect `<ID>`.
4. **Conform & Line Budgets:**
   - Every new `pub` item in gated crates (`vibe-requirements`, `vibe-cli`) must carry `#[specmark::spec(implements = "...")]` citing an **existing** baseline anchor (e.g. `spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND`) and a doc-comment doctest (` ```no_run ... ``` `).
   - Every touched `.rs` file must be `< 600` physical lines (`wc -l`).

#### Mandatory Verification Before Committing
Run and verify all pass:
1. `bash tools/cargo-test-ran.sh -p vibe-cli --test cli_fold_and_specmap_overlay` — include and pass at least 5 tests:
   - `fold_and_apply_alias_both_work`
   - `specmap_missing_config_exits_zero_with_or_without_change`
   - `specmap_check_with_change_native_add_doc_root_inline_fact_and_nickname`
   - `specmap_check_with_change_openspec_and_speckit`
   - `specmap_project_write_and_post_fold_check`
2. `cargo test --locked -p vibe-cli --lib specmap`
3. `cargo test --locked -p vibe-cli --test cli_change_apply --test cli_change_apply_openspec --test cli_capabilities --test inspector_help`
4. `cargo test --locked -p vibe-requirements`
5. `cargo check --locked --workspace --all-targets` and `cargo check --locked --target x86_64-pc-windows-gnu -p vibe-cli -p vibe-requirements`
6. `cargo fmt --all -- --check` (or `rustfmt --edition 2024 --check` on all touched `.rs` files if untouched files have drift; verify `git diff` touches only your write perimeter), `wc -l` `< 600` on every touched `.rs` file, `cargo xtask fs-guard check` (0 stale, 0 violations), `cargo xtask conform check` (0 new findings).

Commit cleanly on `sdu/SDU-01a` (no AI attribution, no push) and report commit SHA, per-file line counts, and test totals.
Placement: this machine (local), the user named it.
