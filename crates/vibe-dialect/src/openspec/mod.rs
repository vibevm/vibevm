//! The edition `openspec/2.2` of the dialect `openspec` (PROP-082): the
//! files of an OpenSpec directory read into lowered documents, lowered
//! changes and diagnostics. The module owns its lexer; no other edition
//! uses it (PROP-081 EDITION-ADDRESS-IMMUTABILITY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#EDITION-IDENTITY");

pub mod baseline;
pub mod lex;

use crate::diagnostic::{Diagnostic, Severity};

/// One diagnostic of this edition (PROP-081 DIAGNOSTIC-FIELDS): the source
/// file as the source tree names it, its lines when there are any, no
/// address (a recipe does not know the coordinate) and no fix.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE")]
pub fn diagnostic(
    severity: Severity,
    code: &'static str,
    message: String,
    file: &str,
    lines: Option<(u32, u32)>,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message,
        file: Some(file.to_string()),
        start_line: lines.map(|(start, _)| start),
        end_line: lines.map(|(_, end)| end),
        address: None,
        fix: None,
    }
}

#[cfg(test)]
mod lex_tests;
