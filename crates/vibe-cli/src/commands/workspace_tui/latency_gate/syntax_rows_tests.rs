use super::syntax_rows::{
    cascade_byte_limit, measure_cascade_smoke, measure_theme_switch_zero_reparse, syntax_fixture,
};

#[test]
fn cascade_byte_limit_matches_contract_formula() {
    assert_eq!(cascade_byte_limit(120, 36), 38_656);
    assert_eq!(cascade_byte_limit(80, 24), 19_456);
    assert_eq!(cascade_byte_limit(240, 70), 138_496);
}

#[test]
fn syntax_fixture_generates_exact_target_sizes_for_rust_and_ts() {
    let rs = syntax_fixture("rs", 4096);
    assert_eq!(rs.len(), 4096);
    assert!(rs.contains("fn item_"));
    let ts = syntax_fixture("ts", 4096);
    assert_eq!(ts.len(), 4096);
    assert!(ts.contains("function item_"));
}

#[test]
fn cascade_smoke_recolors_visible_rows_within_cascade_limit_and_theme_switch_has_zero_reparses() {
    let report = measure_cascade_smoke(120, 36);
    assert!(
        report.changed_color_rows >= 8,
        "block-comment cascade must change token color on >=8 visible rows, got {}",
        report.changed_color_rows
    );
    assert!(
        report.cumulative_repaint_bytes <= cascade_byte_limit(120, 36),
        "cascade repaint {} B exceeded limit {} B",
        report.cumulative_repaint_bytes,
        cascade_byte_limit(120, 36)
    );
    assert!(
        report.immediate_bytes <= 600,
        "immediate keystroke {} B exceeded 600 B hard limit",
        report.immediate_bytes
    );

    let (parse_delta, fg_changed) = measure_theme_switch_zero_reparse();
    assert_eq!(
        parse_delta, 0,
        "theme switch must not trigger tree-sitter reparse"
    );
    assert!(
        fg_changed,
        "theme switch must update rendered foreground colors"
    );
}
