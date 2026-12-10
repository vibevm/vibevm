# Frozen Mode 2 Contract — `unified-specdoc-dialects-2026-12`

**VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
**Spec Anchors:**
- `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`
- `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`
- `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`

---

## 1. `vibe-specdoc` Shared Dialect Fragment Surface (`crates/vibe-specdoc/src/dialect_fragment.rs`)

Re-exported from `vibe_specdoc::dialect_fragment`:

```rust
use crate::doc::{Block, HeadingAttrs, Relation, StatusEl};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentFactOrigin {
    pub id: String,
    /// 1-based physical line offset within the supplied fragment (1 = first line of fragment).
    pub local_start_line: u32,
    pub local_end_line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentIssueKind {
    InvalidId,
    DuplicateId { first_local_line: u32 },
    UnsupportedConstruct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentIssue {
    pub kind: FragmentIssueKind,
    pub local_start_line: u32,
    pub local_end_line: u32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerMetaLine {
    NotMetadata,
    Status(StatusEl),
    Relation(Relation),
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadingBraceOutcome {
    Plain,
    Parsed {
        clean_title: String,
        id: String,
        kind: Option<crate::doc::UnitKind>,
        key: Option<String>,
        labels: Vec<String>,
    },
    Invalid(String),
}

/// Parse one trimmed owner-preamble line (`@status:...`, point `<status .../>`, or `@relates:<verb> <uri>`).
pub fn parse_owner_meta_line(trimmed: &str) -> OwnerMetaLine;

/// Parse an optional trailing `{#id kind=... key="..." label="..."}` brace block on an eligible heading.
pub fn parse_heading_brace_attrs(heading_title: &str) -> HeadingBraceOutcome;

/// Returns true iff `block_markdown` (a single paragraph, list, table, or single-paragraph blockquote,
/// NOT a fenced/indented/HTML block) contains a Vibe fact definition, whole-unit status/requires marker,
/// or malformed committed Vibe directive (`@fact...`, `@status...`, `@requires...`).
/// Ordinary `@alice`, `@fission-ai/openspec`, `@param`, emails, inline backticked `` `@fact:X` ``,
/// `## Heading` (with space), and mid-prose `see ##ID` return `false`.
pub fn has_vibe_carrier_directive(block_markdown: &str) -> bool;

/// Parse one carrier block (plus optional immediately-following fenced code block `(fence_lang, fence_body, fence_local_lines)`
/// when the carrier ends with `@fact/code:<ID>`) using `progress-core`'s exact grammar.
/// On any `FragmentIssue`, returns `Err(Vec<FragmentIssue>)` (non-empty) so the caller emits diagnostics
/// and keeps the raw source block as an inert `text` fence.
pub fn lower_vibe_carrier(
    carrier_markdown: &str,
    following_fence: Option<(Option<&str>, &str, (u32, u32))>,
) -> Result<(Vec<Block>, bool /* consumed_following_fence */, Vec<FragmentFactOrigin>), Vec<FragmentIssue>>;
```

---

## 2. `vibe-dialect` Shared Types & Functions (`crates/vibe-dialect/src/{recipe,blocks,vibe_ledger}.rs`)

### 2.1 `FactOrigin` & `LoweredDocument` (`crates/vibe-dialect/src/recipe.rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactOrigin {
    pub id: String,
    pub start_line: u32,
    pub end_line: u32,
}
```
- `LoweredDocument` gains `pub fact_origins: Vec<FactOrigin>` (re-exported at `vibe_dialect::FactOrigin`).
- `LoweredDocument.units: Vec<UnitOrigin>` and `LOWERED.toml` schema 1 (`manifest.rs` / `tree.rs`) remain **100% section-only and unchanged**!

### 2.2 Enriched Block Lowering (`crates/vibe-dialect/src/blocks.rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredBlocks {
    pub blocks: Vec<BlockNode>,
    pub fact_origins: Vec<FactOrigin>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>);
pub fn lower_blocks_with_origins(markdown: &str, file: &str, first_line: u32) -> LoweredBlocks;
```
- Physical line formula: `physical = first_line.saturating_add(local_one_based.saturating_sub(1))` (1-based inclusive `[start_line, end_line]`).
- `Opaque::FactToken` is removed. HTML blocks, embedded headings, 4-space indented code, thematic breaks, and unrepresentable vanilla containers keep `Opaque::{Html, Heading, Other}` + `opaque-block` (`Severity::Info`).
- When `has_vibe_carrier_directive` is `false`, the block runs through the exact existing vanilla mapper (100% byte-identical output).
- When `has_vibe_carrier_directive` is `true`, `lower_vibe_carrier` runs:
  - `Ok((blocks, consumed_fence, local_origins))` → pushes `BlockNode::plain` for each block (including the bound `Block::Fence { lang, fact: Some(id), text }` if `consumed_fence`), advances past the consumed fence event, and records `FactOrigin`s shifted by `first_line`.
  - `Err(issues)` → maps `FragmentIssueKind::InvalidId` → `diagnostic::INVALID_KEY` (`Severity::Error`), `DuplicateId` → `diagnostic::DUPLICATE_KEY` (`Severity::Error`), `UnsupportedConstruct` → `diagnostic::UNSUPPORTED_CONSTRUCT` (`Severity::Error`), and emits the raw block as `Block::Fence { lang: Some("text"), fact: None, text }` (without adding an extra `opaque-block` Info).

### 2.3 Unified Document ID Namespace Validator (`crates/vibe-dialect/src/vibe_ledger.rs`)
```rust
pub fn collect_live_ids(doc: &SpecDoc) -> std::collections::BTreeMap<String, ()>;

pub fn validate_document_namespace(
    doc: &mut SpecDoc,
    file: &str,
    units: &mut Vec<UnitOrigin>,
    fact_origins: &mut Vec<FactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
);
```
- Walks `doc.id`, all `Section`s (in preorder), and all `Fact` carriers (`Paragraph`, `List`, `Table`, `Quote`; `Fence.fact` is a reference to an already-declared `@fact/code:ID` and is cleared if its carrier fact was demoted).
- Tracks `(id -> first_physical_line)` using `units` and `fact_origins`.
- On any duplicate ID within `doc`, emits `Diagnostic { severity: Severity::Error, code: DUPLICATE_KEY, file: Some(file.into()), start_line, end_line, message: format!("duplicate id `{id}` (first defined on line {first_line})"), .. }` and demotes the later duplicate (`Fact` stripped to plain `Unit { fact: None, text }` + matching `Fence.fact = None` + removed from `fact_origins`; duplicate custom `Section.id` set to `None` with model attrs cleared + removed from `units`) so `vibe_specdoc::from_xml(&vibe_specdoc::to_xml(doc))` ALWAYS succeeds!

---

## 3. Edition-Specific Rules (`USD-02` OpenSpec 2.2 & `USD-03` SpecKit 1.4)

### 3.1 OpenSpec 2.2 (`USD-02`)
- `### Requirement: <Name>` and `#### Scenario: <Name>` stay bare upstream identity lines (no `{#...}` stripping on requirement/scenario headers).
- Owner-preamble metadata lines right after `## Purpose`, `### Requirement: <Name>`, `#### Scenario: <Name>`, and extra H2 headers (before prose/child headings; blank lines permitted between metadata lines):
  - `@status:...` / `<status .../>`: sets `section.status` (second status on same section → `UNSUPPORTED_CONSTRUCT` Error at that physical line).
  - `@relates:<verb> <uri>`: appends `Relation` in written source order alongside `**Refines**:` / `**References**:` / `**Supersedes**:` / `**Serves**:` (malformed `@relates:` → `UNSUPPORTED_CONSTRUCT` Error).
  - Valid metadata lines are omitted from body blocks and excluded from `Purpose` 50-char length and `Requirement` modal `SHALL`/`MUST` checks!
- Extra non-structural H2 sections in capability specs accept `{#id kind=... key="..." label="..."}` via `parse_heading_brace_attrs` (recording `UnitOrigin` when `id` is present; refusing reserved `Purpose` / `Requirements` or malformed brace attributes with `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error).
- `archive.rs::add_tombstones` checks `collect_live_ids(&doc)`: if a derived tombstone ID collides with a live authored `Fact` ID (not a live section), emits `DUPLICATE_KEY` Error naming the colliding fact line & archived requirement and omits the colliding tombstone so XML stays valid.
- Every lowered baseline & change document runs `validate_document_namespace` and populates `LoweredDocument.fact_origins`.

### 3.2 SpecKit 1.4 (`USD-03`)
- Structural headers (`### User Story N - ... (Priority: Pn)`, `## Core Principles` + `### ...` principles, `- **FR-001**: ...`, `- **SC-001**: ...`, `**Acceptance Scenarios**:`) keep their edition identity rules.
  - On non-structural headings (other H2/H3 in `spec.md` & `constitution.md`, plus H2–H6 in plain docs `plan.md`, `tasks.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`), `parse_heading_brace_attrs` sets `id`, `kind`, `key`, `labels` and records a section `UnitOrigin`!
  - On structural headings (`User Story N`, `Edge Cases`, `Key Entities`, `Assumptions`, `Core Principles` children), a brace block whose `id`/`kind`/`key` disagrees with the edition-generated value emits `INVALID_KEY` / `UNSUPPORTED_CONSTRUCT` Error and keeps the structural identity; matching ID with extra `label="..."` enriches `labels`.
- Owner-preamble `@status:...` / `<status .../>` and `@relates:<verb> <uri>` at the start of section bodies and `FR-NNN`/`SC-NNN` items enrich `section.status` / `section.relations` (alongside `[verb spec://...]` trailers, excluded from modal `MUST`/`SHALL` prose check).
- Indented (2+ spaces or tab) fenced code blocks inside `FR-NNN` / `SC-NNN` continuations stay part of the item in `spec/scan.rs` so `@fact/code:ID` inside an `FR-NNN` item binds its indented fenced code block cleanly.
- `questions.rs` containing-unit lookup continues to use section `units` only; every lowered document runs `validate_document_namespace` and populates `LoweredDocument.fact_origins`.

---

## 4. Downstream Consumers & Stealth/Worktree Topology (`USD-04`)

1. **`vibe-facts` (`scan` + `sync`), `vibe-check` (`FactsSyncCheck`), and `vibe facts` CLI:**
   - `vibe_facts::scan::observe_authored_source_anchored(root: &Path, bound_target: Option<&Path>, coordinate: &str, kind: FactsKind) -> Result<AuthoredSourceObservation, RegistryError>` (`observe_authored_source` delegates with `None`): uses `capture_dialect_tree_anchored` for `SourceAnchor::Target` rows and maps `LoweredDocument.fact_origins` onto emitted `FactRow`s so dialect facts carry their exact physical Markdown start line!
   - `vibe_facts::sync::{check_with_target, reconcile_with_target}` (`check` & `reconcile` delegate with `None`): resolves cited host dialect documents directly from anchored in-memory dialect lowering (not stale physical mirrors), and returns `Err` (refusing `--write` with zero registry mutations!) whenever a cited `SourceAnchor::Target` document lacks `bound_target` or fails capture.
   - `vibe_check::check_project_with_target` passes `bound_target` into `FactsSyncCheck::run_with_target`.
   - `vibe facts` CLI (`crates/vibe-cli/src/commands/facts.rs`) flattens `TargetPairArgs` (`--vibe-dir`, `--source-dir`) and resolves via `stealth_select`.
2. **`vibe where` (`crates/vibe-workspace/src/where_ctx/**`):**
   - `WhereSourceContext` (or `WhereReport`) gains optional `pub authored_lines: Option<(u32, u32)>` (`#[serde(skip_serializing_if = "Option::is_none")]`).
   - When `query` is `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` (or `#<ANCHOR>` matching a dialect unit/fact), `WhereReport::inspect_anchored` resolves `editable_source_path` (`<vibe_root>/...` for `Project`, `<bound_target>/...` for `Target`), verifies mirror/source freshness, and looks up `<ANCHOR>` in the in-memory lowered document's `units` (`UnitOrigin`) and `fact_origins` (`FactOrigin`) to populate exact `authored_lines: Some((start_line, end_line))` and render `:<start>-<end>` in human output!
3. **`vibe coverage` (`crates/vibe-requirements/src/sources.rs` + `crates/vibe-trace/**` + `crates/vibe-cli/src/commands/coverage.rs`):**
   - `vibe-requirements/src/sources.rs`: host `SourceCoord` carries `bound_target: Option<PathBuf>` from `SelectedWorkspace.bound_target` and calls `observe_authored_source_anchored`.
   - `vibe-trace`: `HostTraceCoverage::with_target(workspace_root: PathBuf, bound_target: Option<PathBuf>)` (`commands/coverage.rs` passes `selected.bound_target.clone()`): when `bound_target` is `Some(target)`, scans code `specmark` items/edges in `target` (as well as workspace code roots if any) and includes `.vibe/mirrors/<checkout_key(target)>/<mount>/*.xml` lowered spec units rebasing their logical URIs to `spec://<coord>/<mount>/<doc>#<ANCHOR>`.

---

## 5. Non-Negotiable Quality & Hygiene Gates (Every Wave)
- Every modified or created `.rs` file strictly `< 600` physical lines (`wc -l`).
- `rustfmt --edition 2024 --check` clean; zero `unsafe`; zero `.unwrap()`/`.expect()` in non-test production code.
- `cargo xtask fs-guard check` (`0 stale`, `0 violations`) and `cargo xtask conform check` (`0 new`).
- Zero AI attribution in commits/code/comments; no `git push`.
