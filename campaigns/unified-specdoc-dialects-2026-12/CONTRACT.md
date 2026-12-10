# Frozen Mode 2 Contract (Post-Gate-F Rev 2) — `unified-specdoc-dialects-2026-12`

**VibeSDD Change:** `chg-13ad0ce0c218103374dd575fdb939a00`
**Spec Anchors:**
- `spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS`
- `spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT`
- `spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT`

---

## 1. `vibe-specdoc` Shared Dialect Fragment Surface (`crates/vibe-specdoc/src/dialect_fragment.rs`)

Re-exported from `vibe_specdoc::dialect_fragment` (uses `crate::doc::{Block, Relation, StatusEl, UnitKind}` and internal `crate::md_attrs::{heading_attrs, parse_status_line, relation_line}` — zero `doc.rs` edits!):

```rust
use crate::doc::{Block, Relation, StatusEl, UnitKind};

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
        kind: Option<UnitKind>,
        key: Option<String>,
        /// Assigned to `section.label` (singular `Vec<String>` on `vibe_specdoc::doc::Section`).
        labels: Vec<String>,
    },
    Invalid(String),
}

pub fn parse_owner_meta_line(trimmed: &str) -> OwnerMetaLine;
pub fn parse_heading_brace_attrs(heading_title: &str) -> HeadingBraceOutcome;
pub fn has_vibe_carrier_directive(block_markdown: &str) -> bool;

pub fn lower_vibe_carrier(
    carrier_markdown: &str,
    following_fence: Option<(Option<&str>, &str, (u32, u32))>,
) -> Result<(Vec<Block>, bool /* consumed_following_fence */, Vec<FragmentFactOrigin>), Vec<FragmentIssue>>;
```

---

## 2. `vibe-dialect` Shared Types & Functions (`crates/vibe-dialect/src/{recipe,blocks,vibe_ledger}.rs`)

### 2.1 `DialectFactOrigin` & `LoweredDocument` (`crates/vibe-dialect/src/recipe.rs`)
Named `DialectFactOrigin` so it NEVER collides with `vibe_facts::FactOrigin` (`Spec | Code` enum in `vibe-facts/src/lib.rs:137`)!
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectFactOrigin {
    pub id: String,
    pub start_line: u32,
    pub end_line: u32,
}
```
- `LoweredDocument` gains `pub fact_origins: Vec<DialectFactOrigin>` (re-exported at `vibe_dialect::DialectFactOrigin`).
- `LoweredDocument.units: Vec<UnitOrigin>` and `LOWERED.toml` schema 1 (`manifest.rs` / `tree.rs`) remain **100% section-only and unchanged**.

### 2.2 Enriched Block Lowering (`crates/vibe-dialect/src/blocks.rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredBlocks {
    pub blocks: Vec<BlockNode>,
    pub fact_origins: Vec<DialectFactOrigin>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>);
pub fn lower_blocks_with_origins(markdown: &str, file: &str, first_line: u32) -> LoweredBlocks;
```
- Physical line formula: `physical = first_line.saturating_add(local_one_based.saturating_sub(1))` (1-based inclusive `[start_line, end_line]`), using `Some(start_line)` / `Some(end_line)`, `address: None`, `fix: None` on `Diagnostic`.
- `Opaque::FactToken` is removed; HTML, embedded headings, 4-space indented code, thematic breaks, and unrepresentable vanilla containers retain `Opaque::{Html, Heading, Other}` + `opaque-block` Info.
- Malformed Vibe directives emit `INVALID_KEY` / `DUPLICATE_KEY` / `UNSUPPORTED_CONSTRUCT` (`Severity::Error`) and retain the raw block as `Block::Fence { lang: Some("text".into()), fact: None, text }` without adding `opaque-block`.

### 2.3 Unified Document ID Namespace Validator & Collision Precedence (`crates/vibe-dialect/src/vibe_ledger.rs`)
```rust
/// Spec-vocabulary documents only (dialect lowering never emits doc-genre slots).
/// `structural_ids` lists edition-owned section/title IDs that MUST NEVER be demoted
/// (e.g. title ID, OpenSpec Purpose/Requirements/requirements/scenarios, SpecKit USN/FR-NNN/SC-NNN/USN-ACk/principles).
pub fn validate_document_namespace(
    doc: &mut SpecDoc,
    file: &str,
    title_line: Option<u32>,
    structural_ids: &std::collections::BTreeSet<String>,
    units: &mut Vec<UnitOrigin>,
    fact_origins: &mut Vec<DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
);
```
- **Deterministic Collision Precedence Law (Gate F Blocker 2):**
  1. **Edition-owned `structural_ids` (and `doc.title.id` when structural) ALWAYS WIN**, even if an authored `@fact:FR-001` or custom `{#FR-001}` appeared earlier in physical line order! The authored non-structural occurrence loses and is demoted, while the structural section & its `UnitOrigin` stay 100% intact (preserving SpecKit `FR-001` / question ownership and OpenSpec requirement identity!).
  2. Between two authored non-structural occurrences (custom `{#id}` vs `Fact`, or `Fact` vs `Fact`), the **earlier physical occurrence wins** and the later occurrence loses.
  3. Demoting a losing `Fact` occurrence strips ONLY that specific `Unit.fact = None`, clears `Fence.fact = None` ONLY on the immediately-following bound fence of THAT carrier occurrence (never touching a valid earlier code-fact carrier with the same ID!), and removes ONLY the matching `(id, start_line, end_line)` entry from `fact_origins`. Demoting a losing custom `Section` sets `section.id = None`, clears its model attributes (`kind = None`, `key = None`, `label.clear()`, `relations.clear()`), and removes its `UnitOrigin`.
  4. Emits `DUPLICATE_KEY` (`Severity::Error`) at the losing occurrence's physical range naming the winning line (or `"reserved/structural unit"` when line is `None`).
  5. Postcondition: `vibe_specdoc::from_xml(&vibe_specdoc::to_xml(doc)) == Ok(doc.clone())` ALWAYS holds.

---

## 3. Edition-Specific Rules (`USD-02` OpenSpec 2.2 & `USD-03` SpecKit 1.4)

### 3.1 OpenSpec 2.2 (`USD-02`)
- `### Requirement: <Name>` and `#### Scenario: <Name>` remain bare upstream identity headers.
- Leading owner-preamble `@status:...` / `<status .../>` and `@relates:<verb> <uri>` lines under `## Purpose`, `### Requirement:`, `#### Scenario:`, and extra H2s enrich `section.status` and `section.relations` (omitted from prose blocks and excluded from `Purpose` 50-char and `Requirement` `SHALL`/`MUST` rule checks).
- Extra non-structural H2 sections accept `parse_heading_brace_attrs` (assigning `section.label = labels` and recording `UnitOrigin`; refusing reserved `Purpose`/`Requirements`).
- `archive.rs`: add `add_tombstones_checked(doc: &mut SpecDoc, fates: &BTreeMap<String, Fate>, file: &str, fact_origins: &[DialectFactOrigin], diagnostics: &mut Vec<Diagnostic>)` (preserving `add_tombstones` wrapper if needed for existing unit tests): live sections suppress tombstones per `PROP-082#TOMBSTONES-FROM-ARCHIVE`; if a derived tombstone ID collides with a live `Fact` ID in `fact_origins`, emit `DUPLICATE_KEY` (`Severity::Error` on baseline; downgraded in archive space per `archive.rs:190`) at the colliding fact's `start_line..=end_line` and omit the colliding tombstone so XML stays valid.

### 3.2 SpecKit 1.4 (`USD-03`)
- Structural headers (`User Story N`, `Edge Cases`, `Key Entities`, `Assumptions`, `Core Principles` children, `FR-NNN`, `SC-NNN`, `USN-ACk`) register their IDs in `structural_ids` and keep edition identity. Non-structural headings in `spec.md`, `constitution.md`, and plain feature docs (`plan.md`, `tasks.md`, `research.md`, `data-model.md`, `quickstart.md`, `contracts/*.md`) accept `parse_heading_brace_attrs` (assigning `section.label = labels` and recording `UnitOrigin`).
- Owner-preamble `@status:` / `<status .../>` and `@relates:` enrich sections and `FR-NNN` / `SC-NNN` items (excluded from modal `MUST`/`SHALL` checks).
- Indented (2+ spaces or tab) fenced code blocks stay inside `FR-NNN` / `SC-NNN` continuations in `spec/scan.rs` so `@fact/code:ID` binds cleanly.

---

## 4. Downstream Consumers & Stealth/Worktree Topology (`USD-04`)

1. **Checkout-Authorized `vibe-facts` Census, Fail-Closed `sync`, `FactsSyncCheck` & `vibe facts` CLI (Gate F Blockers 3 & 7):**
   - Preserve `AuthoredFact` and `observe_authored_source(source_root: &Path, package_coordinate: &str, source_kind: SourceKind) -> Result<AuthoredSourceObservation, RegistryError>` 100% struct- and signature-compatible!
   - Add `observe_authored_source_anchored(source_root: &Path, bound_target: Option<&Path>, package_coordinate: &str, source_kind: SourceKind) -> Result<AuthoredSourceObservation, RegistryError>` using an anchored multi-row capture helper that passes **ALL `node_rows(manifest)`** (preserving sibling mount exclusions!) and held-root witness rechecks!
   - Add an additive located dialect fact query in `vibe-facts` (`LocatedDialectFact { pub address: String, pub status: Option<(Stage, State)>, pub source_file: PathBuf, pub start_line: u32, pub end_line: u32 }`) keyed by full `spec://...#<ID>` address from `LoweredDocument.fact_origins`!
   - Fail-closed `sync::check_with_target` & `sync::reconcile_with_target` (`check` & `reconcile` delegate with `None`, returning `Result<Vec<SyncMismatch>, RegistryError>`):
     - Partition cited `origin="spec"` paths into declared dialect mounts vs native paths *before* `declared::load` (uncited dialect rows are untouched).
     - For any cited dialect row: require the declared source directory to exist as a directory on the admitted root (`project_root` for `Project`, `bound_target` for `Target`), capture & recheck all witnesses before any registry write, and lower in memory. If `bound_target` is `None` for a `Target` row, or the declared dialect directory is absent, or capture/recheck fails, return `Err(RegistryError::...)` with **ZERO registry mutations** (NEVER treat an unavailable/absent mount or unselected checkout as a deleted fact!).
   - Wire `FactsSyncCheck::run_with_target` inside `vibe_check::check_project_with_target` (`vibe-check/src/lib.rs`, `<= 4` net lines).
   - Flatten `TargetPairArgs` onto `FactsArgs` in `vibe-cli/src/commands/facts.rs` and resolve via `stealth_select::selected` for host scan/sync commands (keeping installed-package queries in `facts/selected.rs` scoped to the selected Vibe node).
2. **Per-Hit `authored_lines` in `vibe where` (Gate F Blocker 4):**
   - Add `#[serde(skip_serializing_if = "Option::is_none")] pub authored_lines: Option<(u32, u32)>` on **`WhereHit`** (`where_ctx/report.rs`), updating all `WhereHit` constructors including `where_ctx/provider.rs`!
   - When `WhereReport::inspect_anchored` queries an exact `spec://<group>/<name>/<mount>/<doc>#<ANCHOR>` URI or `#<ANCHOR>` shorthand matching a dialect document, verify **both** source and output mirror hashes (`where_ctx/sources.rs`), resolve `editable_source_path` (`project_root` vs `bound_target`), and populate `WhereHit.authored_lines` from `LoweredDocument.units` (`UnitOrigin`) or `LoweredDocument.fact_origins` (`DialectFactOrigin`), rendering `:<start>-<end>` in `commands/where_cmd.rs`!
3. **Unit-Struct-Compatible `HostTraceCoverage` & Conservative Provenance (Gate F Blockers 5 & 8):**
   - Keep `pub struct HostTraceCoverage;` as a **unit struct** (`&HostTraceCoverage` and existing callers in `vibe-mcp` / `vibe-workflow` / `change/review.rs` remain 100% untouched!).
   - Add `HostTraceCoverage::with_target(selected_root: PathBuf, bound_target: Option<PathBuf>) -> TargetedHostTraceCoverage` implementing `TraceCoverageProvider`:
     - When `bound_target` is `None`, delegates identically to `HostTraceCoverage`.
     - When `bound_target` is `Some(target)`: scans code `specmark` items/edges in `target` (qualifying item file keys by root if needed so no cross-root collision occurs), scans `<selected_root>/.vibe/mirrors/<checkout_key(target)>/<mount>/**/*.xml` for declared `Target` mounts (verifying mirror freshness via `LOWERED.toml` hashes — never indexing stale mirrors or sibling checkouts — and rebasing logical URIs to `spec://<coord>/<mount>/<doc>#<ANCHOR>`), and sets combined `MapObservation.state = MapState::Unknown` (`head = None`) whenever `target` and `workspace_root` do not share a single verified clean Git HEAD!
   - Host ` cargo xtask specmap` covers project-mounted XML mirrors (`core-ai-native-specmap`'s `xmlspec.rs` already indexes `<section id>` and `<p>`/`<item>` facts out of the box), while `vibe coverage` covers both project-mounted and Overlay Stealth `Target`-mounted topologies.
