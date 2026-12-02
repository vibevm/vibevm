//! The envelope, its JSON form, the closed code list and the order.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST"
);

use super::*;

fn diagnostic(
    file: Option<&str>,
    start: Option<u32>,
    code: &'static str,
    message: &str,
) -> Diagnostic {
    Diagnostic {
        severity: Severity::Info,
        code,
        message: message.to_string(),
        file: file.map(str::to_string),
        start_line: start,
        end_line: start,
        address: None,
        fix: None,
    }
}

#[test]
fn all_codes_are_the_closed_list_in_byte_order() {
    let table = [
        "already-applied",
        "ambiguous-key",
        "carried-mirror-mismatch",
        "child-unaccounted",
        "conflicting-operations",
        "duplicate-key",
        "fold-would-reformat",
        "invalid-key",
        "invalid-text-edit",
        "link-missing",
        "link-void",
        "lowered-stale",
        "near-miss-key",
        "no-modal-word",
        "no-scenario",
        "not-applied",
        "opaque-block",
        "post-verify-mismatch",
        "short-purpose",
        "source-unavailable",
        "stale-base",
        "target-exists",
        "target-missing",
        "unit-rule-violated",
        "unpinned-base",
        "unsupported-construct",
        "unsupported-edition",
        "unsupported-target-format",
    ];
    assert_eq!(ALL_CODES, table);
    assert!(
        ALL_CODES
            .windows(2)
            .all(|pair| pair[0].as_bytes() < pair[1].as_bytes())
    );
    assert_eq!(CARRIED_MIRROR_MISMATCH, "carried-mirror-mismatch");
    assert_eq!(UNSUPPORTED_EDITION, "unsupported-edition");
    assert_eq!(SHORT_PURPOSE, "short-purpose");
}

#[test]
fn a_diagnostic_is_the_eight_member_object() {
    let diagnostic = Diagnostic {
        severity: Severity::Info,
        code: OPAQUE_BLOCK,
        message: "an HTML block is kept verbatim as text".to_string(),
        file: Some("openspec/specs/session/spec.md".to_string()),
        start_line: Some(19),
        end_line: Some(21),
        address: None,
        fix: None,
    };
    assert_eq!(
        serde_json::to_string_pretty(&diagnostic).unwrap(),
        "{\n  \"severity\": \"info\",\n  \"code\": \"opaque-block\",\n  \"message\": \"an HTML block is kept verbatim as text\",\n  \"file\": \"openspec/specs/session/spec.md\",\n  \"start_line\": 19,\n  \"end_line\": 21,\n  \"address\": null,\n  \"fix\": null\n}"
    );
}

#[test]
fn severities_spell_lowercase() {
    let spelled: Vec<&str> = [Severity::Error, Severity::Warning, Severity::Info]
        .into_iter()
        .map(Severity::as_str)
        .collect();
    assert_eq!(spelled, ["error", "warning", "info"]);
    assert_eq!(serde_json::to_string(&Severity::Info).unwrap(), "\"info\"");
}

#[test]
fn sort_diagnostics_orders_by_file_lines_code_message_and_drops_repeats() {
    let mut list = vec![
        diagnostic(Some("specs/b/spec.md"), Some(1), NO_SCENARIO, "b"),
        diagnostic(Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD, "a"),
        diagnostic(None, None, UNSUPPORTED_EDITION, "no file"),
        diagnostic(Some("specs/a/spec.md"), Some(3), OPAQUE_BLOCK, "z"),
        diagnostic(Some("specs/a/spec.md"), Some(3), DUPLICATE_KEY, "y"),
        diagnostic(
            Some("specs/a/spec.md"),
            None,
            UNSUPPORTED_CONSTRUCT,
            "whole file",
        ),
        diagnostic(Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD, "a"),
    ];
    sort_diagnostics(&mut list);
    let order: Vec<(Option<&str>, Option<u32>, &str)> = list
        .iter()
        .map(|d| (d.file.as_deref(), d.start_line, d.code))
        .collect();
    assert_eq!(
        order,
        vec![
            (None, None, UNSUPPORTED_EDITION),
            (Some("specs/a/spec.md"), None, UNSUPPORTED_CONSTRUCT),
            (Some("specs/a/spec.md"), Some(3), DUPLICATE_KEY),
            (Some("specs/a/spec.md"), Some(3), OPAQUE_BLOCK),
            (Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD),
            (Some("specs/b/spec.md"), Some(1), NO_SCENARIO),
        ]
    );
}
