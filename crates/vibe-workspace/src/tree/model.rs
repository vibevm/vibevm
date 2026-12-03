//! The serde model for `vibe tree --json` (PROP-036 §2.7).
//!
//! These `#[derive(Serialize)]` types mirror the shipped JSON Schema at
//! `crates/vibe-cli/resources/package-tree.schema.v1.json` field-for-field.
//! Optional fields that the reference instance emits as `null` are modelled
//! as `Option<T>` **without** `skip_serializing_if`, so the wire form always
//! carries the key (matching the schema's `["…", null]` unions). Fields whose
//! schema `enum` has no `null` member (`load.origin`, `source.kind`) are
//! non-nullable — a value is always computed, or the key is omitted.
//!
//! Display state (TUI mode, ordering, tab, selection) is deliberately absent:
//! it is TUI-only and never part of the machine surface (PROP-036 §2.7).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#json");

use serde::Serialize;

/// The one and only schema version this producer emits (PROP-036 §2.7).
pub const SCHEMA_VERSION: u32 = 1;

/// The root document — one object, validated against the v1 schema.
#[derive(Debug, Serialize)]
pub struct PackageTree {
    pub schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    pub project: Project,
    pub roots: Vec<String>,
    pub packages: Vec<Package>,
    pub boot: Boot,
    pub in_place_specs: Vec<InPlaceSpec>,
    pub diagnostics: Vec<Diagnostic>,
}

/// `project` — the analysed project's context.
#[derive(Debug, Serialize)]
pub struct Project {
    pub root: String,
    pub name: Option<String>,
    pub is_workspace: bool,
    /// The host project's self coordinate (B-031) — `<group>/<name>` from the
    /// manifest, or the bare name when the project declares no `group`. A
    /// display string, like the `host_namespace` it replaced. Serialised under
    /// the legacy key `host_namespace` to keep the v1 `vibe tree --json` schema
    /// stable (the field rename is Rust-internal; the wire key is unchanged).
    #[serde(rename = "host_namespace")]
    pub self_coord: String,
}

/// One resolved package (one object per lock entry — the unique set; the
/// tree edges live in [`Package::dependencies`], PROP-036 §2.12).
#[derive(Debug, Serialize)]
pub struct Package {
    pub id: String,
    pub group: String,
    pub name: String,
    pub kind: String,
    pub version: String,
    /// Whether this node is the maintainer-authored package half of a bridge.
    /// Omitted for ordinary packages so their v1 JSON remains byte-stable.
    #[serde(skip_serializing_if = "is_false")]
    pub bridge: bool,
    /// Authors of the package-owned bytes. Bridge upstream authors remain on
    /// [`UpstreamSource`] and are never merged into this list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    /// Upstream identity is deliberately separate from [`Package::source`]:
    /// `source` says where the bridge package bytes came from, while this says
    /// what foreign project those package bytes adapt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Upstream>,
    pub content_hash: Option<String>,
    pub source: Option<Source>,
    pub load: Load,
    pub condition: Condition,
    pub dependencies: Vec<String>,
    /// Text-render-only visibility provenance (PROP-050 ##VIBE-WHY): the
    /// ` [friends-chain]` / ` [via-override: …]` suffix the plain renderer
    /// appends to a member admitted through the friend closure or an
    /// override — empty for a plain root-edge arrival. Never serialised:
    /// the v1 `--json` contract is frozen and the annotation is
    /// text-render only.
    #[serde(skip)]
    pub provenance_suffix: String,
}

impl Package {
    /// Compact text marker shared by the plain and interactive trees.
    pub fn bridge_suffix(&self) -> String {
        if !self.bridge {
            return String::new();
        }
        let Some(upstream) = &self.upstream else {
            return " [bridge]".to_string();
        };
        if let Some(describes) = &upstream.describes {
            return format!(" [bridge -> {describes}]");
        }
        if let Some(source) = upstream.sources.first() {
            let extra = upstream.sources.len().saturating_sub(1);
            return if extra == 0 {
                format!(" [bridge -> {}]", source.url)
            } else {
                format!(" [bridge -> {} +{extra}]", source.url)
            };
        }
        " [bridge]".to_string()
    }
}

/// Foreign provenance adapted by a bridge package. This is not the package's
/// registry/install source and contains no machine-local cache location.
#[derive(Debug, Serialize)]
pub struct Upstream {
    pub describes: Option<String>,
    pub sources: Vec<UpstreamSource>,
}

/// One independently authenticated external source behind a bridge.
#[derive(Debug, Serialize)]
pub struct UpstreamSource {
    pub name: String,
    pub url: String,
    #[serde(rename = "ref")]
    pub source_ref: Option<String>,
    pub commit: String,
    pub tree_oid: String,
    pub content_hash: String,
    /// Authors of these upstream bytes. Never merged with the bridge
    /// package's own authorship surface.
    pub upstream_authors: Vec<String>,
    pub license: String,
    pub license_path: String,
    pub license_url: String,
    pub license_file_sha256: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// `source` — where the bytes came from on this install (informational).
#[derive(Debug, Serialize)]
pub struct Source {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<SourceKind>,
    pub url: Option<String>,
    #[serde(rename = "ref")]
    pub git_ref: Option<String>,
    pub commit: Option<String>,
}

/// `load` — the *effective* boot lane a package lands in (PROP-036 §2.3–§2.5).
#[derive(Debug, Serialize)]
pub struct Load {
    #[serde(rename = "type")]
    pub load_type: LoadType,
    pub transitive: bool,
    pub declared: Option<DeclaredLink>,
    pub origin: LoadOrigin,
    pub in_static_md: bool,
    pub in_index_md: bool,
    pub boot_path: Option<String>,
}

/// `condition` — the boot entry's `when` gate (PROP-036 §2.5).
#[derive(Debug, Serialize)]
pub struct Condition {
    pub present: bool,
    pub raw: Option<String>,
    pub kind: Option<ConditionKind>,
    pub value: Option<String>,
}

impl Condition {
    /// The unconditional condition — no `when` gate.
    pub fn absent() -> Self {
        Condition {
            present: false,
            raw: None,
            kind: None,
            value: None,
        }
    }
}

/// `boot` — the two committed boot lanes and their sizes.
#[derive(Debug, Serialize)]
pub struct Boot {
    /// Successors are populated only by v2 enrichment, never serialized in v1.
    #[serde(skip)]
    pub renamed_anchors: Vec<RenamedAnchor>,
    /// The generated static lane's own file name for THIS project:
    /// `STATIC.xml` under an XML spec target, `STATIC.md` otherwise
    /// (PROP-045 ##STATIC-FOLLOWS-THE-TARGET). It lives on `boot` rather
    /// than on [`StaticLane`] because the text surfaces must name the lane
    /// even when none is committed yet (`STATIC.xml: (none)`), so the name
    /// cannot ride the optional lane itself. Never serialised: the v1
    /// `boot` object is closed (`additionalProperties: false` in
    /// `package-tree.schema.v1.json`), so this is a render-only fact like
    /// [`Package::provenance_suffix`].
    #[serde(skip)]
    pub static_lane_name: String,
    pub static_md: Option<StaticLane>,
    pub index_md: IndexLane,
}

/// A tombstone and its declared successor, without resolving the successor.
#[derive(Serialize, Debug, Eq, PartialEq)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS")]
pub struct RenamedAnchor {
    pub old_uri: String,
    pub heir_uri: String,
    pub document: String,
}

/// Outcome of reading a committed boot lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LaneState {
    Present,
    Absent,
    Unreadable,
}

/// `boot.static_md` — the decompiled `STATIC.md` lane (PROP-036 §2.8).
#[derive(Debug, Serialize)]
pub struct StaticLane {
    pub present: bool,
    pub path: String,
    pub bytes: u64,
    pub lines: u64,
    pub contributions: Vec<StaticContribution>,
    pub state: LaneState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One `<!-- vibe:static … -->` region of `STATIC.md`.
#[derive(Debug, Serialize)]
pub struct StaticContribution {
    pub order: u64,
    pub origin: String,
    pub source_path: String,
    pub bytes: u64,
    pub lines: u64,
    pub embeds: Vec<EmbedSpan>,
    /// SHA-256 of the raw body bytes, in lowercase hex.
    #[serde(skip)]
    pub content_sha256: String,
    /// First twelve hex digits of `content_sha256`.
    #[serde(skip)]
    pub hash12: String,
    /// Inclusive byte offset of the body in the static lane.
    #[serde(skip)]
    pub body_start: usize,
    /// Exclusive byte offset of the body in the static lane.
    #[serde(skip)]
    pub body_end: usize,
}

/// A nested `<!-- embed: … -->` span attributed inside a static region.
#[derive(Debug, Serialize)]
pub struct EmbedSpan {
    pub address: String,
    pub start_line: u64,
    pub end_line: u64,
}

/// `boot.index_md` — the `INDEX.md` dynamic lane.
#[derive(Debug, Serialize)]
pub struct IndexLane {
    pub present: bool,
    pub path: String,
    pub static_pointer: Option<String>,
    pub entries: Vec<IndexEntry>,
    pub state: LaneState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One `[[entry]]` of `INDEX.md`. `kind` is the read-timing axis
/// (`when`-gated ⇒ `dynamic`), NOT the package load type (PROP-036 §2.7).
#[derive(Debug, Serialize)]
pub struct IndexEntry {
    pub order: u64,
    pub path: String,
    pub kind: IndexKind,
    pub when: Option<String>,
}

/// One collected in-place boot-lane spec marker (PROP-036 §2.9).
#[derive(Debug, Serialize)]
pub struct InPlaceSpec {
    pub carrier: Carrier,
    pub address: String,
    pub file: String,
    pub line: u64,
    pub resolved: bool,
    pub target_package: Option<String>,
}

/// One non-fatal diagnostic (PROP-036 §2.10). Constructed by the diagnostics
/// engine — today the root-drift check (`super::diagnostics`).
#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    pub locator: Option<String>,
    /// spec:// URI of the REQ this diagnostic enforces (scaffold-F). Every
    /// diagnostic names the contract it speaks for, so a reader jumps straight
    /// to the governing spec; required, because a diagnostic without a citable
    /// REQ is a diagnostic without a defined meaning.
    pub spec_ref: String,
}

/// Effective lane a package's boot snippet actually built into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoadType {
    Static,
    Dynamic,
    None,
}

/// Consumer-declared link for a direct root edge (`null` = not declared).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeclaredLink {
    Static,
    Dynamic,
    StaticTransitive,
    StaticHard,
}

/// Why `load.type` has its value (PROP-036 §2.3–§2.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LoadOrigin {
    Declared,
    Suggested,
    Default,
    StaticTransitive,
    WhenForced,
    None,
}

/// The kind of `when` condition (v1: only `os`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ConditionKind {
    Os,
}

/// `INDEX.md` read-timing kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexKind {
    Static,
    Dynamic,
}

/// Resolution path that produced a lockfile entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Registry,
    Git,
    Override,
    Path,
    Embedded,
    /// Project-local `packages/` (PROP-030 §3.3) — portable per-project.
    Local,
}

/// The carrier of an in-place spec marker (PROP-036 §2.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Carrier {
    #[serde(rename = "@spec")]
    AtSpec,
    #[serde(rename = "#use")]
    Use,
    #[serde(rename = "#embed")]
    Embed,
    #[serde(rename = "#source")]
    Source,
}

/// A diagnostic severity. `Warn` is constructed by the root-drift diagnostic
/// (PROP-036 §2.10); `Info` / `Error` are reserved for the deferred
/// stale-artifacts check and so are not yet constructed — the schema (and the
/// wire enum) keep all three. The `dead_code` allow scopes exactly those two
/// not-yet-built variants; it retires when stale-artifacts lands.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warn,
    Error,
}
