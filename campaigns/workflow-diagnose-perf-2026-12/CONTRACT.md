# Contract — `workflow-diagnose-perf-2026-12`

- **Baseline SHA:** `399df2babfabc586bfb1070aa972a7d6d78b81a6` (`main`, tag `v1.0.15`)
- **Control level:** `collab` — **FROZEN & CONFIRMED by owner at Architectural Gate (2026-12-07)**
- **Target:** Eliminate the `>90s` hang on repositories with agent worktrees and accelerate `vibe workflow diagnose` (and its MCP twin `workflow_diagnose`) on large monorepos (`vibevm`: `>90s` / `4.16s` → `<0.5s`) while preserving all `PROP-093` / `PROP-095` / `PROP-096` fail-closed, TOCTOU, determinism, and `vibe-safefs` confinement invariants.

---

## 1. Frozen Owner Selections (Mode 1 Decision Sheet)

| Fork | Owner Selection | Normative / Behavioral Contract |
|---|---|---|
| **D1** | **D1-A** | In `diagnose` `Tree::walk`, skip any non-root directory whose direct children include `.git` (linked worktrees & nested clones) AND exclude `.claude`, `.agents`, `.opencode`, `.qwen`, `.worktrees`, `.zcode` from `Tree::walk` (preserving direct skill probes in `installed()` and keeping `.cursor/rules/`, `.github/`, `.specify/`, `.kiro/` walked). Fixes the `>90s` hang and eliminates the `WF-UNSAFE-PATH` slop mismatch on those directories. |
| **D2** | **D2-A** | Two-pass top-down `source_level()`: evaluate `L3 → L2 → L1` (filenames + `docs`/`docs/rfc*` dirs) BEFORE reading `.rs/.go/.py/.ts/.js/.java/.c/.cpp` bytes; only read source bytes when `L3/L2/L1` are all absent (pure `L0a/L0b` domains still fail closed to `"unknown"` on unreadable/non-UTF-8 source files). |
| **D3** | **D3-B** | Fold Cargo workspace members (declared by a parent `[workspace].members` Cargo manifest and lacking their own `vibe.toml`, dialect marker, or adopt cohort marker) into their workspace root domain in both `diagnose` and `slop::walk`, and amend `PROP-093#WF-CONSUMER-DIAGNOSE` accordingly. Unblocks `d.owns()` in `evidence::health()` for Rust workspaces whose `specmap.toml` scans workspace `crates/`. |
| **D4** | **D4-B** | Add optional `--domain <rel-path>` to `vibe workflow diagnose` (CLI) and optional `domain` property to MCP `workflow_diagnose` (with `read::check_path` / `WF-UNSAFE-PATH` containment, strict CLI↔MCP JSON parity, and `strict_arguments_sweep.rs` update). Default (no flag) behavior remains full-consumer diagnosis across all discovered domains. Do NOT add `--no-slop`. |
| **D5** | **D5-A** | Prune the 240 stale local worktrees in `/data/git/vibevm/.claude/worktrees/` after verifying none are active (strictly operational, separate from code commits; benchmark before & after cleanup so D1-A is ALSO proven live against the 240 worktrees first!). |

---

## 2. Included Internal Performance & Hygiene Optimizations (No Product Fork)

1. **Conform file-length compliance (`F-12`):** Split `crates/vibe-workflow/src/diagnose.rs` (currently 599/600 lines) into focused submodules (e.g., `diagnose/tree.rs`, `diagnose/installed.rs`) so every touched file stays well under the 600-line `conform` cap.
2. **Pre-partitioned domain ownership & marker discovery (`F-05`):**
   - Replace `O(R × F × B)` `Domain::files()`/`owns()` and `O(R × E × B)` error scans with a single `O(F · depth)` `owner_of` partition (handling non-boundary `mounts` `source` via `owner_of(source)`).
   - Compute `tree.markers()` only on parent directories of `openspec`, `.specify`, `specs`.
   - Guard `catalog()` on `vibevm` dir presence; reuse opened `Pinned` handles via `read_source_bytes_in` inside `installed()`.
3. **Zero-fork Git blob verification & `evidence.rs` speedups (`F-03`, `F-06`):**
   - Deduplicate `w.blobs` before verifying; replace per-blob `git cat-file blob` spawns with in-process Git blob hashing (40-hex OID → `ring::digest::SHA1_FOR_LEGACY_USE_ONLY`, 64-hex OID → `sha2::Sha256`, verifying `ls-tree` object type `== "blob"` and regular mode `0o100644 | 0o100755`, fail-closed on anything else).
   - Pre-index `entries` and `derived` by parent path (`O(E + F + D)` instead of `O(D × (E + F))`).
   - Remove strictly redundant inner `revision(root)` (`evidence.rs:232`, preserving the outer TOCTOU bracket at `evidence.rs:254, 292, 298`).
   - Skip `revision()` when `requirements.is_empty()` and `specmap.toml` is absent.
   - Fast-path attribute-less opening XML tags in `xml_facts()` (`evidence.rs:489`).
4. **Fix `O(N²)` XML copy in `slop/spec_smells.rs` & edge scans (`F-02`, `F-07`):**
   - Slice XML opening tags to `>` (`tag_end`) instead of copying to EOF on every tag (`spec_smells.rs:146, 159-162`).
   - Replace `O(|units| × |edges|)` and `O(|facts| × |edges|)` linear scans (`spec_smells.rs:321, 397`) with indexed sets/maps.
   - Stream `serde_json::to_writer(&mut sha256_writer, &files)` in `slop/mod.rs:221` (byte-identical digest, zero full-corpus `Vec<u8>` allocation).
5. **Eliminate redundant workspace/accelerator/specmap/git work & parallelize domains (`F-04`, `F-07`):**
   - Share `Workspace::discover_selected` / `Project` across `slop::snapshot_held` and `accelerator::inspect` (avoiding 2× per domain recursive workspace manifest parsing).
   - Cache `observed_host_map`, `head(project)`, and root `vibe.toml` across domains within a single `diagnose_held` call.
   - Execute independent per-domain `slop::attach()` runs in parallel with a bounded `std::thread::scope` pool (`available_parallelism()`), preserving deterministic sorted output and `vibe-safefs` ancestry checks.
   - Ensure `slop::walk()` respects the same Cargo workspace-member folding as `diagnose` (D3-B) while preserving its own 12-name `excluded()` filter and fail-closed symlink/non-UTF-8 semantics.

---

## 3. Explicit Non-Goals / Rejected Approaches

- No `.gitignore` parsing in `Tree::walk` or `slop::walk`.
- No on-disk caching (`.vibe/` stays strictly untouched by read-only `diagnose` / `slop`).
- No removal of outer TOCTOU `revision()` / `snapshot()` brackets in `evidence.rs`.
- No `--no-slop` opt-out flag.
- No changes to Ed25519 signing, `workflow decide`, or `vibe-safefs` confinement guarantees.

---

## 4. Verification & Acceptance Criteria

1. All existing tests in `vibe-workflow`, `vibe-cli` (`workflow_cli`, `workflow_mcp_parity`, `trinity_*`, `mcp_inventory_tests`), and `vibe-mcp` (`strict_arguments_sweep`) pass without weakening any assertion.
2. New behavioral tests prove:
   - Nested `.git` worktrees & `.claude`/`.worktrees` dirs are skipped and do not trigger `WF-UNSAFE-PATH` or hang `diagnose` (D1-A).
   - Two-pass `source_level()` skips reading source bytes on L1–L3 domains while remaining fail-closed on pure L0a/L0b domains (D2-A).
   - Cargo workspace members without their own `vibe.toml`/dialect/cohort fold into the workspace root domain in both `diagnose` and `slop`, while nested `vibe.toml`/dialect/non-member crates remain distinct domains (D3-B).
   - `--domain <rel>` in CLI and `domain` in MCP `workflow_diagnose` match byte-for-byte and reject path escapes with `WF-UNSAFE-PATH` (D4-B).
   - In-process Git blob verification rejects symlinks/trees/gitlinks/tampered bytes and matches `ls-tree` SHA-1 & SHA-256 blobs identically (F-03).
3. Benchmark proof on `/data/git/vibevm` and `~/git/system-vibevm` (`vibe workflow diagnose --path .` and `--domain .`).
4. Full repository gates: `cargo xtask specmap` (after `PROP-093`/`PROP-096` updates), `cargo xtask fs-guard check`, `cargo xtask conform check`, `cargo test -p vibe-workflow`, `cargo test -p vibe-mcp`, `vibe check --path .`.
