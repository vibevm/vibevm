# Entry WDP-04 — Scoped `diagnose_held_domain` / `diagnose_domain` & Lazy `import_dialect::PreviewContext`

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** `WDP-01`, `WDP-03` (`WDP-03` exposes `pub(crate) fn slop::excluded`)
- **Write area:**
  - `crates/vibe-workflow/src/diagnose.rs`
  - `crates/vibe-workflow/src/diagnose/import.rs`
  - `crates/vibe-workflow/src/tracks/import_dialect.rs`
  - `crates/vibe-workflow/tests/diagnose_domain_scope.rs` (new)
- **Read files:**
  - `crates/vibe-workflow/src/diagnose.rs`
  - `crates/vibe-workflow/src/diagnose/tree.rs`
  - `crates/vibe-workflow/src/diagnose/import.rs`
  - `crates/vibe-workflow/src/tracks/import_dialect.rs`
  - `crates/vibe-workflow/src/slop/mod.rs`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-workflow --test diagnose_domain_scope`

## Pre-Made Decisions

1. **Conform rules (`no-unwrap-in-domain`, 600-line `src/` cap, specmark + doctest):**
   - ZERO `.unwrap()` or `.expect()` in production `src/` files.
   - Keep `diagnose.rs` and `import_dialect.rs` strictly under 580 lines.
   - Annotate both new `pub fn` items (`diagnose_domain` and `diagnose_held_domain`) with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]` and a concise compilable doc-test.
2. **Public library API (`crates/vibe-workflow/src/diagnose.rs`):**
   - Keep existing `pub fn diagnose(root: &Path)` and `pub fn diagnose_held(project: &Project)` delegating to `diagnose_held_domain(project, None)`.
   - Add:
     - `pub fn diagnose_domain(root: &Path, domain: Option<&str>) -> Result<Diagnosis, WorkflowErrorCode>`
     - `pub fn diagnose_held_domain(project: &Project, domain: Option<&str>) -> Result<Diagnosis, WorkflowErrorCode>`
   - **Exact normalization & fail-closed validation for `Some(raw)` (100% parity with `vibe-mcp` `check_path`):**
     - Do **NOT** strip trailing `/`.
     - If `raw == "."`: `target = ""`.
     - Otherwise: call `let (parents, leaf) = vibe_safefs::split_relative(raw).map_err(|_| WorkflowErrorCode::UnsafePath)?;` (rejects `""`, trailing `/`, `..`, absolute paths, `\`, `:`).
     - If any segment in `parents.iter().chain(std::iter::once(&leaf))` satisfies `ignored(seg) || crate::slop::excluded(seg)`: return `Err(WorkflowErrorCode::UnsafePath)`.
     - Verify held directory existence without following symlinks:
       - `let Some(parent_dir) = project.dir_if_present(&parents.iter().map(String::as_str).collect::<Vec<_>>()).map_err(|_| WorkflowErrorCode::UnsafePath)? else { return Err(WorkflowErrorCode::PrerequisiteMissing); };`
       - Match `parent_dir.child_kind(&leaf).map_err(|_| WorkflowErrorCode::UnsafePath)?`:
         - `Some(ChildKind::Directory)` => valid `target = raw`
         - `Some(ChildKind::Link | ChildKind::Special)` => `Err(WorkflowErrorCode::UnsafePath)`
         - `None | Some(ChildKind::Regular)` => `Err(WorkflowErrorCode::PrerequisiteMissing)`
     - **Single-domain evaluation for `Some(target)`:**
       - Return `mixed: false` and `domains` containing ONLY the selected domain row (skipping all other domains' `evidence`, `import`, `adopt`, `catalog`, and `slop` work!).
       - If `!native.contains_key(target) && mounts.contains_key(target)`: merge `tree.markers(target)` into `mounts[target]` if `roots.contains(target)`, build that single mounted row, run `slop::attach` on it, and return.
       - Otherwise: evaluate the single row for `base = target` (works whether `target` is in `roots` OR is an existing non-boundary subdirectory, since `Domain::files()`/`dirs()`/`errors()` handle non-boundary roots via `owner_of(target)`), run `slop::attach` on it, and return.
3. **Lazy `PreviewContext` in `import_dialect.rs` & `diagnose/import.rs`:**
   - Add `#[derive(Default)] pub(crate) struct PreviewContext` in `crates/vibe-workflow/src/tracks/import_dialect.rs` using `std::cell::OnceCell`:
     - `head: OnceCell<Result<Option<String>, Error>>`
     - `root_manifest: OnceCell<Result<Option<(Option<vibe_core::manifest::SpecFormat>, bool)>, Error>>` where outer `Option` distinguishes **absent `vibe.toml`** (`None`) from **present `vibe.toml`** (`Some((spec_format, enrolled))`, with `(None, false)` when present-but-unparseable — preserving all three `setup_actions` branches byte-for-byte!).
   - Expose `pub(crate) fn held_with_schemas_cached<'a>(..., ctx: &PreviewContext)` called by `diagnose/import.rs`, and keep `pub(crate) fn held_with_schemas` as a thin wrapper passing `&PreviewContext::default()`.

## Required Tests (`crates/vibe-workflow/tests/diagnose_domain_scope.rs`)

Add `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]`:
1. `diagnose_held_domain_dot_returns_only_root_matching_full_diagnose_root_row`: in a hybrid consumer with root `.` + nested `child/Cargo.toml` + `external/openspec/`, verify `diagnose_held_domain(&project, Some("."))` returns `mixed == false`, `domains.len() == 1`, `domains[0].domain == "."`, and its `level`, `witnesses`, `routes`, and `snapshot` match the `"."` row of `diagnose_held(&project)`.
2. `diagnose_held_domain_nested_selects_child_and_rejects_escapes_and_missing`: verify `Some("external")` returns only `external` (`L4a`), `Some("../escape")`, `Some("/etc")`, `Some("external/")`, `Some(".claude")`, and (under `#[cfg(unix)]`) a symlink directory return `WorkflowErrorCode::UnsafePath`, and `Some("does-not-exist")` and a regular file return `WorkflowErrorCode::PrerequisiteMissing`.

## Tempting Overreach (Not in this entry)

- Do NOT modify `vibe-cli`, `vibe-mcp`, or `PROP-093`/`PROP-096` (those belong to `WDP-05a`/`WDP-05b`).
- Do NOT add `--no-slop`.
