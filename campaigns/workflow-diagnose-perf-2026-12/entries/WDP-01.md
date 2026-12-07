# Entry WDP-01 — Tree Walk Pruning, Top-Down `source_level`, Cargo Workspace Folding & `diagnose/tree.rs` Split

- **Planning baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6`
- **Prerequisites:** none
- **Write area:**
  - `crates/vibe-workflow/src/diagnose.rs`
  - `crates/vibe-workflow/src/diagnose/tree.rs` (new)
  - `crates/vibe-workflow/tests/diagnose_perf_and_scope.rs` (new)
  - `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- **Read files:**
  - `crates/vibe-workflow/src/diagnose.rs`
  - `crates/vibe-workflow/src/diagnose/evidence.rs`
  - `crates/vibe-workflow/src/diagnose/import.rs`
  - `crates/vibe-workflow/tests/diagnose_distinguishes_consumer_domains.rs`
  - `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- **Check:** `bash tools/cargo-test-ran.sh -p vibe-workflow --test diagnose_perf_and_scope`
- **Lead post-step:** Run `cargo xtask specmap` on `main` and amend `specmap.json` into the same commit, then verify `cargo test -p vibe-workflow` and `cargo xtask conform check`.

## Pre-Made Decisions

1. **Conform rules (`no-unwrap-in-domain`, 600-line `src/` cap):**
   - ZERO `.unwrap()` or `.expect()` in production `src/` files.
   - Extract `ignored`, `Tree`, `Partition`, `cargo_workspace_members`, `cargo_workspace_matches`, `owner_of`, and `Domain` into `crates/vibe-workflow/src/diagnose/tree.rs` with `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");` at top. Keep both `diagnose.rs` and `diagnose/tree.rs` under 500 lines.
   - Visibility & re-exports: declare `pub(super)` on `Tree` (and its fields `dirs`, `files`, `errors`), `Partition`, `Domain` (and its fields `root`, `project`, `tree`, `boundaries`, `partition` plus methods `owns`, `text`, `files`, `dirs`, `errors`, `source_level`), and `ignored`. Re-export `tree::{Domain, Partition, Tree, ignored}` in `diagnose.rs` alongside `join`, `local`, `DomainRow`, `installed`, `is_vibesdd_group`, `SDD_GROUP`, `LEGACY_GROUP` so `evidence.rs` and `import.rs` keep compiling unchanged. Remove unused `ChildKind` import from `diagnose.rs`. Update both `Domain { ... }` struct literals in `diagnose_held` to include `partition: &partition`.
2. **D1-A exclusions (`Tree::walk` + `ignored`):**
   - Expand `ignored(name)` to:
     `".git" | ".vibe" | "target" | "node_modules" | "vibedeps" | "vibepacks" | ".claude" | ".agents" | ".opencode" | ".qwen" | ".worktrees" | ".zcode"`
   - Keep `.cursor`, `.github`, `.specify`, `.kiro` walked.
   - Concrete `Tree::walk` rule: after `let Ok(names) = project.child_names(dir)`, if `!root.is_empty() && names.iter().any(|n| n == ".git")`, return immediately without inserting `root` or any children. Otherwise, when `!root.is_empty()`, insert `root.to_owned()` into `self.dirs` (remove the pre-recursion `self.dirs.insert(path.clone())` from the parent loop).
3. **D3-B Cargo workspace-member folding (`pub(crate)` helpers in `diagnose/tree.rs`):**
   - `pub(crate) fn cargo_workspace_members(project: &Project, ws_root: &str) -> Option<(Vec<String>, Vec<String>)>`: reads `join(ws_root, "Cargo.toml")`, parses TOML, extracts `[workspace].members` (`Vec<String>`) and optional `[workspace].exclude` (`Vec<String>`). Returns `None` if `[workspace]` or `members` is absent/invalid.
   - `pub(crate) fn cargo_workspace_matches(rel_from_ws: &str, members: &[String], exclude: &[String]) -> bool`: matches normalized relative paths (trimming leading `./` and trailing `/`), supporting `*` (single path segment) and `**` (zero or more segments), returning `members.any(match) && !exclude.any(match)`.
   - In `diagnose_held`:
     - Collect candidate `Cargo.toml` dirs, `vibe.toml` dirs (`native`), non-Cargo manifest dirs (`package.json`, `go.mod`, `pyproject.toml`), `cohort_marker` dirs, and L4 dialect marker dirs.
     - For every directory with a `Cargo.toml` defining `[workspace].members`, load `(members, exclude)`.
     - Fold (omit from `roots` and `boundaries`) any directory `dir` where `!dir.is_empty()` whose ONLY domain trigger is `Cargo.toml` (not in `native`, no non-Cargo manifest, no `cohort_marker`, no L4 dialect marker) AND some ancestor `ws_root` has `(members, exclude)` matching `local(ws_root, dir)`.
     - Standalone `child/Cargo.toml` not matched by a parent `[workspace]` stays an independent domain.
4. **`O(F·depth)` ownership partitioning + exact L4 marker suffix scan + `catalog()` guard + `installed()` `Pinned` reuse:**
   - `Partition::build(tree, boundaries)`: `owner_of(path, &boundaries_set)` walks `cur = path`, then parent (`rsplit_once('/').map(|(p, _)| p).unwrap_or("")`) until `boundaries_set.contains(cur)` (always hits `""`). Single pass over `tree.files`, `tree.dirs`, `tree.errors` (already sorted `BTreeSet<String>`) appends into `HashMap<&str, Vec<&str>>` preserving exact `BTreeSet` order.
   - `Domain::files()`: if `self.boundaries.contains(self.root)`, iterate `partition.files_for(self.root)` skipping `p == self.root`; otherwise (non-boundary `mounts` `source` edge case) look up `bucket = owner_of(self.root, boundaries)` and filter `partition.files_for(bucket)` by `local(self.root, p).is_some()`. Same for `dirs()` and `errors()`.
   - Fast L4 marker discovery: instead of calling `tree.markers(d)` on every `d` in `tree.dirs`, check only candidate directories obtained by exact suffix stripping on `d in &tree.dirs`:
     - `d.strip_suffix("/openspec")`
     - `d.strip_suffix("/.specify")`
     - `d.strip_suffix("/.kiro/specs")`
     and insert `cand` into `roots` whenever `!tree.markers(cand).is_empty()` (root `""` is already in `roots`).
   - In `catalog()`: return early unless `d.tree.dirs.contains(&join(d.root, "vibevm"))`.
   - In `installed()`: bind `let Some(skill_dir) = project.dir_if_present(&dest.split('/').collect::<Vec<_>>()).ok()? else { continue; };` and read skill files via `project.read_source_bytes_in(&skill_dir, p)` instead of `project.read_source_bytes(&format!("{dest}/{p}"))`.
5. **D2-A top-down `source_level()`:**
   - Pass 1 (zero file reads): scan `self.files()` and `self.dirs()` to populate `L3` (`levels[0]`), `L2` (`levels[1]`, including `docs/rfc*` dirs), `L1` (`levels[2]`, including `docs` dir), and record candidate source `(path, rel)` pairs for `.rs/.go/.py/.js/.ts/.java/.c/.cpp`.
   - If any of `L3`, `L2`, `L1` is non-empty, set `row.witnesses` and return that highest level immediately without reading source bytes.
   - Pass 2 (only when `L3`, `L2`, `L1` are all empty): iterate candidate source files in sorted order, read UTF-8 bytes via `self.text(path)` (failing closed with `row.missing.push(path.into()); return "unknown";` on unreadable/non-UTF-8), classify `L0b` vs `L0a`.
6. **Spec update (`vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`):**
   - In `#WF-CONSUMER-DIAGNOSE`, document: excluding non-root nested `.git` directories and agent/worktree directories (`.claude`, `.agents`, `.opencode`, `.qwen`, `.worktrees`, `.zcode`) from domain tree discovery while verifying skill projections directly; folding Cargo `[workspace].members` lacking their own manifest/dialect/cohort into the workspace root domain; evaluating `L3`–`L1` witnesses before reading source bytes for `L0b`/`L0a`.

## Required Tests (`crates/vibe-workflow/tests/diagnose_perf_and_scope.rs`)

Add `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE")]` on each test:
1. `skips_nested_git_worktrees_and_agent_dirs_without_slop_unsafe_path`: temp consumer with `vibe.toml`, `.claude/worktrees/wt1/{.git,vibe.toml,Cargo.toml}`, `scratch-wt/{.git,Cargo.toml}`, and (under `#[cfg(unix)]`) a symlink inside `.claude/worktrees/wt1/link`; verify `diagnose` returns only `.`, zero `WF-UNSAFE-PATH` in `missing`, and zero symlink error poisoning.
2. `source_level_top_down_skips_source_reads_when_l1_present_but_fails_closed_at_l0`: verify a domain with `README.md` + non-UTF-8 `src/bad.rs` (`[0xff]`) grades as `L1` with `"README.md"` in `witnesses`, while a domain with ONLY non-UTF-8 `src/bad.rs` grades as `"unknown"` with non-empty `missing`.
3. `cargo_workspace_members_fold_into_root_while_independent_domains_remain_separate`: Cargo workspace (`members = ["crates/*"]`, `exclude = ["crates/excluded"]`) with `crates/a/{Cargo.toml,README.md}` (folded into `.`, with no L1–L3 at root), `crates/with-vibe/{Cargo.toml,vibe.toml}`, `crates/with-dialect/{Cargo.toml,openspec/...}`, `crates/with-kiro/{Cargo.toml,.kiro/specs/...}` (also verifying L4c suffix-stripping!), `crates/excluded/Cargo.toml`, and `standalone/Cargo.toml`; verify `domains` excludes `"crates/a"`, includes all 5 independent child domains, and root `"."` row has `"crates/a/README.md"` in `witnesses`.

## Tempting Overreach (Not in this entry)

- Do NOT modify `diagnose/evidence.rs`, `slop/`, `accelerator/`, `vibe-cli`, or `vibe-mcp`.
- Do NOT add `.gitignore` parsing or on-disk caches.
