##subagent-quiet-clause

# Worker Brief — Wave 1a (`USD-01`): `vibe-specdoc` Dialect Fragment Adapter & `vibe-dialect` Enriched Block Lowering, `DialectFactOrigin`, and Precedence-Aware ID Ledger

**Role:** Mode 3 Implementer for `USD-01` (`unified-specdoc-dialects-2026-12`, parallel with `USD-05`)
**Pinned Base Revision:** `75dd084a8f90dc649fd6e77ba915a8c87e774599` (already checked out on branch `usd/USD-01` in `vibevm-builder-6`)
**Target Branch:** `usd/USD-01` (commit locally on `usd/USD-01`; do NOT `git push`)
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`

## Mandatory Reading (Read ONLY These Campaign Docs + Relevant Code in Your Crates)
1. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/CONTRACT.md`
2. `/data/git/vibevm/campaigns/unified-specdoc-dialects-2026-12/entries/USD-01.md`

Do NOT read `vibevm/vibespecs/boot/**` (the 145k boot lane).

## Standing Rules
- **Zero AI attribution:** No `Co-authored-by` or AI credit anywhere. Use Conventional Commits (e.g. `feat(dialect): unify vibe-specdoc carrier grammar and precedence-aware ID ledger`).
- **No `git push`:** Commit cleanly on `usd/USD-01` only.
- **Strict `< 600` physical lines** on EVERY modified/created `.rs` file (`wc -l <file>` `< 600`). Do NOT edit `vibe-specdoc/src/doc.rs` (589 lines). If extracting shared carrier helpers from `md_in.rs` (556 lines), keep `md_in.rs < 590` and split `dialect_fragment` into submodules if needed.
- **Zero `unsafe`**, **zero `.unwrap()`/`.expect()` in non-test production code**, keep `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- **Environment:** Use `TMPDIR=/tmp` and your worktree's own default `target/` directory (do NOT point `CARGO_TARGET_DIR` at `/data/git/vibevm/target`, because `USD-05` is building in parallel!).

## Authorized Write Area (STRICTLY DISJOINT FROM `USD-05`)
Everything in `entries/USD-01.md`:
- `crates/vibe-specdoc/src/{lib.rs,dialect_fragment.rs,dialect_fragment/**,dialect_fragment_tests.rs,md_attrs.rs,md_in.rs,md_in/**}` *(do NOT touch `doc.rs`!)*
- `crates/vibe-dialect/src/{lib.rs,recipe.rs,blocks.rs,vibe_ledger.rs}`
- `crates/vibe-dialect/tests/{blocks_lowering.rs,blocks_containers.rs,vibe_fragment_tests.rs}`
- Exact 7 `LoweredDocument` struct-literal compatibility updates (`fact_origins: Vec::new()`):
  - `crates/vibe-dialect/src/openspec/mod.rs`
  - `crates/vibe-dialect/src/openspec/change/document.rs`
  - `crates/vibe-dialect/src/speckit/constitution.rs`
  - `crates/vibe-dialect/src/speckit/other.rs`
  - `crates/vibe-dialect/src/speckit/spec.rs`
  - `crates/vibe-dialect/tests/patch_edits.rs`
  - `crates/vibe-dialect/tests/render_tree.rs`

You may read any file under `crates/vibe-specdoc/**`, `crates/progress-core/**`, and `crates/vibe-dialect/**` read-only.

## Critical Implementation Checkpoints
1. **Exact Frozen Types & Signatures (`CONTRACT.md` §1 & §2):**
   - Downstream Wave 2 (`USD-02`, `USD-03`, `USD-04`) compiles directly against your exported types/functions: `FragmentFactOrigin`, `FragmentIssueKind`, `FragmentIssue`, `OwnerMetaLine`, `HeadingBraceOutcome`, `parse_owner_meta_line`, `parse_heading_brace_attrs`, `has_vibe_carrier_directive`, `lower_vibe_carrier`, `DialectFactOrigin`, `LoweredDocument.fact_origins`, `LoweredBlocks`, `lower_blocks`, `lower_blocks_with_origins`, and `vibe_ledger::validate_document_namespace`. Keep the exact names & signatures in `CONTRACT.md`!
2. **100% Vanilla Fast-Path & Zero False Positives:**
   - Every existing OpenSpec 2.2 and SpecKit 1.4 corpus test in `cargo test --locked -p vibe-dialect` MUST pass 100% unchanged!
   - `has_vibe_carrier_directive` MUST ignore inline backticked `` `@fact:X` ``, `@alice`, `@fission-ai/openspec`, `@param`, emails, `## Heading` (with space), mid-prose `see ##ID`, and JSON `{"k":"{#v}"}`, while catching genuine `##ID`, `@fact:ID`, `@fact/<type>:ID`, `@status:...`, valid stage shorthand `@<stage>[/<state>]` at first post-anchor or last token, point `<status .../>`, `@requires:...`, and malformed committed `@fact...` / `@status...` / `@requires...` attempts!
3. **Precedence-Aware `validate_document_namespace` (`CONTRACT.md` §2.3):**
   - `structural_ids` ALWAYS win over authored custom `{#id}` sections and authored `Fact` IDs regardless of encounter order!
   - Between two authored non-structural definitions, earlier physical line wins and later loses.
   - Demoting a losing `Fact` occurrence strips ONLY that specific `Unit.fact`, clears `Fence.fact` ONLY on THAT carrier's immediately-following bound fence (test two `@fact/code:DUP` blocks in one document!), and removes ONLY that occurrence's `(id, start_line, end_line)` from `fact_origins`.
   - `vibe_specdoc::from_xml(&vibe_specdoc::to_xml(doc)) == Ok(doc.clone())` MUST hold after validation!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` + `wc -l` strictly `< 600` on every modified/created `.rs` file.
2. All 5 named witnesses in `USD-01.md` pass.
3. `TMPDIR=/tmp cargo test --locked -p vibe-specdoc`
4. `TMPDIR=/tmp cargo test --locked -p vibe-dialect`
5. `TMPDIR=/tmp cargo check --locked --workspace --all-targets`
6. `TMPDIR=/tmp cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `TMPDIR=/tmp cargo xtask conform check` (`0 new`).
7. Clean commit on `usd/USD-01` (no `git push`).

Report commit SHA, branch, physical line counts of all modified/created `.rs` files, test counts, and exact exported signatures.
