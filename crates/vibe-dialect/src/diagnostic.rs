//! The diagnostic envelope (PROP-081 §4): one struct for everything a recipe, a fold, a check and a query report, and the one closed list of codes.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ENVELOPE");

use specmark::spec;

/// How serious a diagnostic is (PROP-081 `#DIAGNOSTIC-ENVELOPE`).
///
/// ```
/// use vibe_dialect::Severity;
/// assert_eq!(Severity::Warning.as_str(), "warning");
/// assert_eq!(serde_json::to_string(&Severity::Error).unwrap(), "\"error\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ENVELOPE")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    /// The wire spelling: `error`, `warning` or `info`.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// One diagnostic of a recipe, a fold, a check or a query (PROP-081
/// `#DIAGNOSTIC-ENVELOPE`, `#DIAGNOSTIC-FIELDS`). Its serde form is the
/// eight-member object of `#DIAGNOSTIC-JSON`; it has no `Deserialize`,
/// because `code` is one of the constants of this module.
///
/// ```
/// use vibe_dialect::{Diagnostic, Severity, diagnostic::OPAQUE_BLOCK};
/// let diagnostic = Diagnostic {
///     severity: Severity::Info,
///     code: OPAQUE_BLOCK,
///     message: "an HTML block is kept verbatim as text".to_string(),
///     file: None,
///     start_line: None,
///     end_line: None,
///     address: None,
///     fix: None,
/// };
/// let json = serde_json::to_string(&diagnostic).unwrap();
/// assert!(json.starts_with("{\"severity\":\"info\",\"code\":\"opaque-block\""));
/// assert!(json.ends_with("\"address\":null,\"fix\":null}"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-JSON")]
pub struct Diagnostic {
    pub severity: Severity,
    /// One of the constants of this module, never a string built at run time.
    pub code: &'static str,
    pub message: String,
    pub file: Option<String>,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub address: Option<String>,
    pub fix: Option<String>,
}

/// The documents already hold the result of an operation; a fold skips it (PROP-080).
pub const ALREADY_APPLIED: &str = "already-applied";
/// One name or number would give two units of one document the same id: two scenarios with one name in one requirement (PROP-082), or two user stories with one number in one `spec.md` (PROP-083).
pub const AMBIGUOUS_KEY: &str = "ambiguous-key";
/// A package carries a lowered tree of the current recipe that differs from the tree the consumer derives (CARRIED-MIRROR-UNTRUSTED).
pub const CARRIED_MIRROR_MISMATCH: &str = "carried-mirror-mismatch";
/// A replace drops a live child unit that no remove of the same change names (PROP-080).
pub const CHILD_UNACCOUNTED: &str = "child-unaccounted";
/// A code edge targets a tombstone (PROP-089).
pub const CODE_EDGE_TO_TOMBSTONE: &str = "code-edge-to-tombstone";
/// A delta writer could not acquire the change lock or found its manifest preimage had changed (PROP-086).
pub const CONCURRENT_MANIFEST_EDIT: &str = "concurrent-manifest-edit";
/// Operations of one change contradict each other (PROP-080, PROP-082).
pub const CONFLICTING_OPERATIONS: &str = "conflicting-operations";
/// One key is used twice where it must be unique: two requirements, or two delta entries of one kind, with one name in an OpenSpec file (PROP-082); two units with one key, or two task lines with one task id, in one Spec Kit file (PROP-083); two sibling units in a fold result (PROP-080).
pub const DUPLICATE_KEY: &str = "duplicate-key";
/// A native target document is not byte-stable, so writing it would change bytes the change did not ask for (PROP-080).
pub const FOLD_WOULD_REFORMAT: &str = "fold-would-reformat";
/// Formatting would discard XML comments without explicit consent (PROP-086).
pub const FORMAT_WOULD_DROP_COMMENTS: &str = "format-would-drop-comments";
/// A key gives no valid id under its identity policy, or an id in a dialect file breaks the form its edition requires; no unit and no work item is made from it (PROP-079, PROP-080, PROP-082, PROP-083).
pub const INVALID_KEY: &str = "invalid-key";
/// A patch backend returned text edits that break TEXT-EDIT-RULES; none of them is applied (TEXT-EDIT-RULES).
pub const INVALID_TEXT_EDIT: &str = "invalid-text-edit";
/// A public live unit changed kind (PROP-089).
pub const KIND_CHANGED: &str = "kind-changed";
/// The target of a relation resolves to no unit and no fact: relation state `missing` (PROP-078), reported by `vibe check`; or the story label of a Spec Kit task names no user story of its feature, reported by the recipe (PROP-083).
pub const LINK_MISSING: &str = "link-missing";
/// The target of a relation is a tombstone: relation state `void`, with its heir when one is named (PROP-079), reported by `vibe check`.
pub const LINK_VOID: &str = "link-void";
/// A lowered tree read from a slot was produced by another recipe id or converter recipe than the current one; it is read as it is (SOURCE-SCAN-DIALECT-BRANCH).
pub const LOWERED_STALE: &str = "lowered-stale";
/// A name differs from an existing name only in letter case or in inner whitespace (PROP-082).
pub const NEAR_MISS_KEY: &str = "near-miss-key";
/// A requirement has neither SHALL nor MUST in its body (PROP-082, PROP-083).
pub const NO_MODAL_WORD: &str = "no-modal-word";
/// A local change has no origin captures to refresh (PROP-071).
pub const NO_ORIGINS_TO_REBASE: &str = "no-origins-to-rebase";
/// A requirement has no scenario (PROP-082).
pub const NO_SCENARIO: &str = "no-scenario";
/// `vibe change close` found an operation that is not applied (PROP-080).
pub const NOT_APPLIED: &str = "not-applied";
/// A block of a unit's body is kept verbatim as a fence with info string `text` (OPAQUE-BLOCKS).
pub const OPAQUE_BLOCK: &str = "opaque-block";
/// An OpenSpec removal targets a capability with no baseline spec.
pub const OPENSPEC_REMOVE_ABSENT_BASELINE: &str = "openspec-remove-absent-baseline";
/// A unit read back after writing, or lowered after applying edits in memory, does not have the planned digest (PROP-080, PATCH-POST-VERIFY).
pub const POST_VERIFY_MISMATCH: &str = "post-verify-mismatch";
/// Dependencies in an authored process form a cycle (PROP-088).
pub const PROCESS_CYCLE: &str = "process-cycle";
/// Explicit process selection did not identify one applicable process (PROP-088).
pub const PROCESS_UNKNOWN: &str = "process-unknown";
/// A previously public live anchor disappeared without a tombstone (PROP-089).
pub const REMOVED_WITHOUT_TOMBSTONE: &str = "removed-without-tombstone";
/// The requested replay revision or comparison baseline cannot be resolved (PROP-087, PROP-089).
pub const REPLAY_TARGET_NOT_FOUND: &str = "replay-target-not-found";
/// The Purpose of an OpenSpec capability spec has fewer than 50 characters (PROP-082 #RULE-PURPOSE-LENGTH).
pub const SHORT_PURPOSE: &str = "short-purpose";
/// A package source that the requirements query would not report as available contributes no units (PROP-078#UNITS-SOURCES).
pub const SOURCE_UNAVAILABLE: &str = "source-unavailable";
/// The pin of an operation differs from the current state of its target, or a file changed during the fold (PROP-080).
pub const STALE_BASE: &str = "stale-base";
/// The id that an add or a rename wants is taken (PROP-080), or the archive directory that the fold of an OpenSpec change would create exists already (PROP-082).
pub const TARGET_EXISTS: &str = "target-exists";
/// The target or the parent of an operation is missing (PROP-080).
pub const TARGET_MISSING: &str = "target-missing";
/// A fold result breaks a unit rule of PROP-078 other than the rule on sibling keys (PROP-080), or the planned text of a dialect file breaks a rule of its edition with an Error (PROP-082).
pub const UNIT_RULE_VIOLATED: &str = "unit-rule-violated";
/// An operation has no pin and `--allow-unpinned` was not given (PROP-080).
pub const UNPINNED_BASE: &str = "unpinned-base";
/// Text, a file, a directory or a document path outside the supported grammar of an edition; the text is kept and its lines are named (NOTHING-DROPPED-SILENTLY, PROP-079, PROP-082, PROP-083, PROP-084).
pub const UNSUPPORTED_CONSTRUCT: &str = "unsupported-construct";
/// A dialect row names a dialect and edition that no recipe of the registry reads (UNSUPPORTED-EDITION-REFUSES).
pub const UNSUPPORTED_EDITION: &str = "unsupported-edition";
/// The target form cannot carry the result: Markdown for a document with model attributes or for a slot with a dialect source, a dialect edition without a patch backend, or an operation that the patch backend of its edition cannot express (PROP-078, PROP-080, MARKDOWN-TARGET-REFUSES, PATCH-BACKEND, PROP-082, PROP-083).
pub const UNSUPPORTED_TARGET_FORMAT: &str = "unsupported-target-format";

/// Every code of the closed list, in byte order (PROP-081 `#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST`).
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST"
)]
pub const ALL_CODES: [&str; 38] = [
    ALREADY_APPLIED,
    AMBIGUOUS_KEY,
    CARRIED_MIRROR_MISMATCH,
    CHILD_UNACCOUNTED,
    CODE_EDGE_TO_TOMBSTONE,
    CONCURRENT_MANIFEST_EDIT,
    CONFLICTING_OPERATIONS,
    DUPLICATE_KEY,
    FOLD_WOULD_REFORMAT,
    FORMAT_WOULD_DROP_COMMENTS,
    INVALID_KEY,
    INVALID_TEXT_EDIT,
    KIND_CHANGED,
    LINK_MISSING,
    LINK_VOID,
    LOWERED_STALE,
    NEAR_MISS_KEY,
    NO_MODAL_WORD,
    NO_ORIGINS_TO_REBASE,
    NO_SCENARIO,
    NOT_APPLIED,
    OPAQUE_BLOCK,
    OPENSPEC_REMOVE_ABSENT_BASELINE,
    POST_VERIFY_MISMATCH,
    PROCESS_CYCLE,
    PROCESS_UNKNOWN,
    REMOVED_WITHOUT_TOMBSTONE,
    REPLAY_TARGET_NOT_FOUND,
    SHORT_PURPOSE,
    SOURCE_UNAVAILABLE,
    STALE_BASE,
    TARGET_EXISTS,
    TARGET_MISSING,
    UNIT_RULE_VIOLATED,
    UNPINNED_BASE,
    UNSUPPORTED_CONSTRUCT,
    UNSUPPORTED_EDITION,
    UNSUPPORTED_TARGET_FORMAT,
];

/// Order diagnostics as PROP-081 `#DIAGNOSTIC-ORDER` requires and drop repeats:
/// by `file`, `start_line`, `end_line`, `code`, `message` (an absent value
/// first, strings by bytes, numbers by value); two equal diagnostics are one.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ORDER")]
pub fn sort_diagnostics(diagnostics: &mut Vec<Diagnostic>) {
    diagnostics.sort_by(|a, b| {
        (
            &a.file,
            a.start_line,
            a.end_line,
            a.code,
            &a.message,
            a.severity,
            &a.address,
            &a.fix,
        )
            .cmp(&(
                &b.file,
                b.start_line,
                b.end_line,
                b.code,
                &b.message,
                b.severity,
                &b.address,
                &b.fix,
            ))
    });
    diagnostics.dedup();
}

#[cfg(test)]
mod tests;
