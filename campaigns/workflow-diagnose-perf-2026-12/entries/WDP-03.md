# Entry WDP-03 — `slop` & `accelerator` Speedups, Streamed Digest, D1-A/D3-B Walk Alignment & Bounded Parallel Execution

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** `WDP-01`
- **Write area:**
  - `crates/vibe-workflow/src/slop/mod.rs`
  - `crates/vibe-workflow/src/slop/spec_smells.rs`
  - `crates/vibe-workflow/src/slop/code_signals.rs`
  - `crates/vibe-workflow/src/accelerator/mod.rs`
  - `crates/vibe-workflow/src/accelerator/ai_native.rs`
  - `crates/vibe-workflow/src/diagnose.rs` (only the `slop::attach` loop in `diagnose_held`)
  - `crates/vibe-workflow/tests/slop_perf_and_workspace.rs` (new)
- **Read files:**
  - `crates/vibe-workflow/src/slop/mod.rs`
  - `crates/vibe-workflow/src/slop/spec_smells.rs`
  - `crates/vibe-workflow/src/slop/code_signals.rs`
  - `crates/vibe-workflow/src/accelerator/mod.rs`
  - `crates/vibe-workflow/src/accelerator/ai_native.rs`
  - `crates/vibe-workflow/src/diagnose.rs`
  - `crates/vibe-workflow/src/diagnose/tree.rs`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-workflow --test slop_perf_and_workspace`

## Pre-Made Decisions

1. **Conform rules (`no-unwrap-in-domain`, 600-line `src/` cap):**
   - ZERO `.unwrap()` or `.expect()` in production `src/` files; keep all modified `src/` files strictly under 550 lines.
2. **Fix `O(N²)` XML copy-to-EOF, blob dedup & indexed edge lookups in `slop/spec_smells.rs`:**
   - In XML tag parsing, slice ONLY to the tag's closing `>` (respecting `'...'` / `"..."` quotes):
     ```rust
     let rest = &t[name.len()..];
     let end = tag_end(rest)?;
     scratch.clear();
     scratch.push_str("<status");
     scratch.push_str(&rest[..end]);
     let tag = progress_core::element::lex_element(&scratch, 0)?;
     ```
     (Do NOT slice `&t[name.len()..end]` — `end` is relative to `rest`!)
   - Inside `edges()`, deduplicate `w.blobs` with `HashSet<(&Path, &str)>` keyed by `(b.path.as_path(), b.sha256.as_str())`, inserting after verification.
   - Replace `O(|units| × |edges|)` (`zombie-spec`) and `O(|facts| × |edges|)` (`missing-required-edge`) scans over `Edges = Vec<(Hit, String)>` with `let mut edge_verbs: HashMap<&str, u8> = HashMap::new();` where for each `(e, s)` in `es`:
     - insert `e.subject.as_str()` with `| 1` if `e.identity == format!("{s}:implements:{}", e.subject)`
     - `| 2` if `e.identity == format!("{s}:verifies:{}", e.subject)`
     - `| 0` otherwise.
     Then `zombie-spec` checks `!edge_verbs.contains_key(u.hit.subject.as_str())`, and `missing-required-edge` checks `(edge_verbs.get(h.subject.as_str()).copied().unwrap_or(0) & bit) == 0`.
   - Precompute line-start byte offsets once per Markdown file (`Vec<usize>`) instead of rescanning `lines[..n]` per unit/fact.
3. **Streamed SHA-256 digest & D1-A/D3-B alignment in `slop/mod.rs`:**
   - Expose `pub(crate) fn excluded(name: &str) -> bool` (needed by `WDP-04`) and add `".worktrees" | ".zcode"` to `excluded` alongside the existing 12 names (`.git`, `.vibe`, `target`, `generated`, `node_modules`, `vibepacks`, `vibedeps`, `boot`, `.agents`, `.claude`, `.opencode`, `.qwen`).
   - In `slop::walk()`:
     - When `!base.is_empty() && names.iter().any(|n| n == ".git")`, return `Some(())` immediately (skip non-root nested Git worktrees/clones, matching D1-A so a symlink in a scratch worktree cannot poison `complete`).
     - When `base.is_empty()` and `names.iter().any(|n| n == "Cargo.toml")`, load `ws = crate::diagnose::tree::cargo_workspace_members(project, "")`.
     - When `!base.is_empty()` and `names` contains ONLY `"Cargo.toml"` among the 5 manifest filenames (`vibe.toml`, `package.json`, `go.mod`, `pyproject.toml` absent): if `ws.as_ref().is_some_and(|(m, e)| crate::diagnose::tree::cargo_workspace_matches(base.trim_end_matches('/'), m, e))`, continue descending (fold member into workspace root domain, matching D3-B); otherwise stop descending as before.
   - Replace `sha256_bytes(&serde_json::to_vec(&files)?)` with a `Sha256Writer(sha2::Sha256)` implementing `std::io::Write` + `serde_json::to_writer(&mut writer, &files)` (100% byte-identical SHA-256, zero intermediate `Vec<u8>`).
4. **Eliminate duplicate `Workspace::discover_selected` & `Project::open` in `accelerator/`:**
   - Keep `pub fn inspect(root: &Path) -> Vec<StackObservation>` in `accelerator/mod.rs` public and unchanged in signature!
   - Add `pub(crate) fn inspect_with(project: &Project, selected: Option<&vibe_workspace::SelectedWorkspace>) -> Vec<StackObservation>` in `accelerator/mod.rs` (skipping redundant `Project::open`) and `pub(super) fn inspect_with(selected: Option<&vibe_workspace::SelectedWorkspace>) -> Vec<StackObservation>` in `accelerator/ai_native.rs`.
   - In `slop::snapshot_held`, call `let selected = vibe_workspace::Workspace::discover_selected(dir.path()).ok();` ONCE and pass `selected.as_ref()` to both `accelerator::inspect_with(&project, selected.as_ref())` and `bind(...)`. Keep `bind()` populating `f.source_sha256` identically.
5. **Optimize `code_signals::measure` (`slop/code_signals.rs`):**
   - Scan `files.keys()` up front for any unsupported non-Rust source extension (`.ts`, `.js`, `.py`, `.go`, `.java`, `.c`, `.cpp`) and return `None` immediately before tokenizing `.rs` files.
   - Call `test_signals::mock_only(expr)` ONLY when `is_test` is true.
   - Build `groups` inside the metric loop ONLY when `matches!(metric, "identical-functions" | "duplicate-test-bodies")` (over the already `f.test == test`-filtered `all` — never mix test and non-test functions!).
6. **Bounded parallel `slop::attach` in `diagnose_held` (`crates/vibe-workflow/src/diagnose.rs`):**
   - When `domains.len() <= 1`, run `crate::slop::attach(project, &mut domains[0])` directly.
   - When `domains.len() > 1`, spawn `workers = std::thread::available_parallelism().map(usize::from).unwrap_or(1).min(domains.len())` threads inside `std::thread::scope`, pulling indices via `AtomicUsize`, calling `crate::slop::snapshot_held(project, &domains[idx].domain, "")`, returning `Vec<(usize, Result<SlopSnapshot, WorkflowErrorCode>)>` per worker, then applying results to `domains[idx]` in index order (zero `unsafe`, 100% deterministic).

## Required Tests (`crates/vibe-workflow/tests/slop_perf_and_workspace.rs`)

Add `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY")]`:
1. `streamed_slop_digest_matches_json_bytes_and_is_deterministic`: verify `slop::snapshot` returns exact `sha256(serde_json::to_vec(&files))` on a fixture with XML + Rust files and matches identically across repeated calls.
2. `slop_folds_cargo_workspace_members_and_skips_nested_git_worktrees`: verify `slop::snapshot` on a Cargo workspace root counts `.rs` functions inside folded `crates/a/`, excludes standalone `other/Cargo.toml` and `crates/with-vibe/{Cargo.toml,vibe.toml}`, and skips a nested `wt/{.git,link}` without poisoning `complete`.
3. `spec_smells_handles_large_xml_linearly_and_finds_expected_hits`: build a synthetic 200 KB XML spec with ~2,000 tags and verify `slop::snapshot` completes within `<5s` (vs >30s under `O(N²)`) and reports exact expected spec smell counts.
4. `parallel_diagnose_slop_attach_produces_identical_sorted_output`: create a consumer with 8 nested domains and verify `diagnose` produces byte-identical JSON across repeated runs.

## Tempting Overreach (Not in this entry)

- Do NOT change `SlopSnapshot` wire schema or `source_sha256` format.
- Do NOT touch `diagnose/evidence.rs`, `vibe-cli`, or `vibe-mcp`.
