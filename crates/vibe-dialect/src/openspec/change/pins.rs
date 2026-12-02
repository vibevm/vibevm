//! The pins of an open change matched to its operations (PROP-082 section 7).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING");

use super::OpenChange;
use crate::{
    Diagnostic, LoweredOperation, Severity,
    diagnostic::UNSUPPORTED_CONSTRUCT,
    openspec::{RECIPE_ID, diagnostic},
};
use std::collections::BTreeMap;
use vibe_core::manifest::change::{ChangePins, PINS_FILE};
use vibe_specdoc::names::encode_title;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-MATCHING")]
pub fn apply_pins(
    change: &OpenChange<'_>,
    operations: &mut [LoweredOperation],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(file) = change.direct_file(PINS_FILE) else {
        return;
    };
    let mut report = |severity, message| {
        diagnostics.push(diagnostic(
            severity,
            UNSUPPORTED_CONSTRUCT,
            message,
            &file.path,
            None,
        ))
    };
    let Ok(text) = std::str::from_utf8(&file.bytes) else {
        report(
            Severity::Error,
            "this pins file is not valid UTF-8, so every operation of the change is unpinned"
                .into(),
        );
        return;
    };
    let pins = match ChangePins::parse_str(text) {
        Ok(pins) => pins,
        Err(error) => {
            report(
                Severity::Error,
                format!(
                    "this pins file is refused, so every operation of the change is unpinned: {error}"
                ),
            );
            return;
        }
    };
    if pins.recipe != RECIPE_ID.to_string() {
        let name = &change.name;
        report(
            Severity::Warning,
            format!(
                "pins of change `{name}` were computed by `{}`; check the change, then run `vibe change pin {name} --refresh`",
                pins.recipe
            ),
        );
        return;
    }
    let mut bases: BTreeMap<_, _> = operations
        .iter_mut()
        .map(|op| {
            (
                (op.document.clone(), op.class.as_str(), op.target.clone()),
                &mut op.base,
            )
        })
        .collect();
    for pin in pins.pins {
        if let Ok(target) = encode_title(&pin.key)
            && let Some(base) = bases.remove(&(pin.capability.clone(), pin.class.as_str(), target))
        {
            *base = pin.base.as_wire().map(str::to_string);
        } else {
            report(
                Severity::Info,
                format!(
                    "the pin of `{}` `{}` in `{}` belongs to no operation of the change and is ignored",
                    pin.class.as_str(),
                    pin.key,
                    pin.capability
                ),
            );
        }
    }
}
