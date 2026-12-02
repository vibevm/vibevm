//! The diagnostics of the edition `speckit/1.4` (PROP-083 section 10).
//!
//! One function per rule, each with the code, the severity and the exact
//! message of its fact; in a message a name in braces is the value the rule
//! names and every other character is literal. `file` is the source file,
//! relative to the declared directory. A recipe never sets `address` or
//! `fix`, and a diagnostic never stops lowering (#DIAGNOSTIC-FORM).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#DIAGNOSTIC-FORM");

use crate::diagnostic::{self as codes, Diagnostic, Severity};

/// One diagnostic of this edition; `lines` are its first and last line.
fn make(
    severity: Severity,
    code: &'static str,
    file: &str,
    lines: Option<(u32, u32)>,
    message: String,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message,
        file: Some(file.to_string()),
        start_line: lines.map(|(first, _)| first),
        end_line: lines.map(|(_, last)| last),
        address: None,
        fix: None,
    }
}

/// #RULE-UNCLOSED-REGION for a fence opened at `line`; the file ends at `last`.
pub fn unclosed_fence(file: &str, line: u32, last: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, last)),
        format!(
            "the fence opened at line {line} is never closed; every later line of the file is its content"
        ),
    )
}

/// #RULE-UNCLOSED-REGION for an HTML comment opened at `line`.
pub fn unclosed_comment(file: &str, line: u32, last: u32) -> Diagnostic {
    make(
        Severity::Warning,
        codes::UNSUPPORTED_CONSTRUCT,
        file,
        Some((line, last)),
        format!(
            "the comment opened at line {line} is never closed; every later line of the file is its content"
        ),
    )
}
