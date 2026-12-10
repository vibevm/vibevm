//! `vibe change pin` for a change of a dialect (PROP-082 PIN-COMMAND-FOR-OPENSPEC):
//! the pins of the change's own `vibe-change.toml`, computed against the
//! current documents and written in canonical form.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC");

use vibe_core::manifest::change::{BasePin, ChangePins, PINS_FILE, Pin};

use super::freshness::pin_report;
use super::{DialectChange, DialectChanges, PinReport};

/// What `vibe change pin` does to one open dialect change.
#[derive(Debug, Clone, PartialEq)]
pub struct DialectPins {
    /// The `vibe-change-pin/1` report: the diagnostics of the change directory
    /// first, then the warnings of the pins.
    pub report: PinReport,
    /// The authorized checkout or project containing the pin file.
    pub source_root: std::path::PathBuf,
    /// The source-relative path of the change's `vibe-change.toml`.
    pub path: String,
    /// The canonical text to write; `None` when the bytes would not change
    /// or when the plan is refused.
    pub text: Option<String>,
    /// True when the file holds pins that its reader refuses or that another
    /// recipe computed and `refresh` is false: nothing is written, exit 1.
    pub refused: bool,
}

/// The pins `vibe change pin <id> [--refresh]` writes for the open dialect
/// change that `resolve` named in `read`; `None` only when `change` was not
/// read with `read` (no row of it has the change's mount) or no recipe
/// reads its edition.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
pub fn plan_dialect_pins(
    read: &DialectChanges,
    change: &DialectChange,
    refresh: bool,
) -> Option<DialectPins> {
    let source = read.source_of(change)?;
    let recipe = vibe_dialect::recipe(&change.dialect, &change.edition)?
        .id()
        .to_string();
    let file = format!("{}/{PINS_FILE}", change.lowered.directory);
    let existing = source
        .tree
        .files
        .iter()
        .find(|candidate| candidate.path == file)
        .map(|candidate| candidate.bytes.as_slice());
    let usable = existing.map(|bytes| {
        std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| ChangePins::parse_str(text).ok())
            .is_some_and(|pins| pins.recipe == recipe)
    });
    let refused = !refresh && usable == Some(false);
    let mut report = pin_report(&change.id, &change.operations, &read.documents, refresh);
    let mut diagnostics = change.diagnostics.clone();
    diagnostics.append(&mut report.diagnostics);
    report.diagnostics = diagnostics;
    let pins = report
        .operations
        .iter()
        .filter_map(|row| {
            let lowered = change
                .lowered
                .operations
                .iter()
                .find(|op| op.id == row.id)?;
            let base = match row.after.as_deref()? {
                "absent" => BasePin::Absent,
                digest => BasePin::Digest(digest.to_string()),
            };
            let key = vibe_specdoc::names::decode_title(&lowered.target).ok()?;
            Some(Pin {
                capability: lowered.document.clone(),
                class: lowered.class,
                key,
                base,
            })
        })
        .collect();
    let rendered = ChangePins { recipe, pins }.render();
    let text = (!refused && existing != Some(rendered.as_bytes())).then_some(rendered);
    Some(DialectPins {
        source_root: source.source_root.clone(),
        report,
        path: format!("{}/{PINS_FILE}", change.directory),
        text,
        refused,
    })
}
