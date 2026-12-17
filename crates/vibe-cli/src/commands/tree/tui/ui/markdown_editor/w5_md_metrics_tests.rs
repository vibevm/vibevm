use ropey::Rope;

use super::{
    md_search::{MdSearchState, find_matches_in_rope, replace_all_in_rope},
    metrics::DocumentMetrics,
};
use crate::commands::tree::tui::ui::editor::{EditDelta, SelectionSet, TextDocument};

#[test]
fn document_metrics_updates_words_incrementally_and_defers_telegram_parse() {
    let mut doc = TextDocument::from_str("hello world\nsecond line here\n", None);
    let mut metrics = DocumentMetrics::from_document(&doc, false);
    assert_eq!(metrics.word_count(), 5);
    assert_eq!(metrics.char_count(&doc), doc.len_chars());
    assert!(!metrics.is_dirty(&doc));
    assert_eq!(metrics.telegram_parse_count(), 0);

    // Edit line 0: "hello world" (2 words) -> "one two three" (3 words) => total 6 words.
    let before_words = DocumentMetrics::count_lines_words(doc.rope(), 0..=0);
    let delta = doc.replace_range(
        0..11,
        "one two three",
        SelectionSet::point(0),
        SelectionSet::point(13),
        "edit",
    );
    metrics.apply_delta(&doc, delta, before_words);
    assert_eq!(metrics.word_count(), 6);
    assert!(metrics.is_dirty(&doc));
    assert_eq!(metrics.telegram_parse_count(), 0);

    // Enabling telegram mode triggers lazy parse once and caches issue lookup.
    let _report = metrics.ensure_telegram_report(&doc);
    assert_eq!(metrics.telegram_parse_count(), 1);
    let _report2 = metrics.ensure_telegram_report(&doc);
    assert_eq!(metrics.telegram_parse_count(), 1);

    // Undo restores exact original text => !is_dirty and 5 words.
    let before_undo = DocumentMetrics::count_lines_words(doc.rope(), 0..=0);
    let (undo_delta, _) = doc.undo().expect("undo");
    metrics.apply_delta(&doc, undo_delta, before_undo);
    assert_eq!(metrics.word_count(), 5);
    assert!(!metrics.is_dirty(&doc));

    let _ = EditDelta {
        start_line: 0,
        old_end_line: 0,
        new_end_line: 0,
        char_start: 0,
        old_char_len: 0,
        new_char_len: 0,
    };
}

#[test]
fn rope_markdown_search_and_replace_all_are_case_insensitive_literal() {
    let rope = Rope::from_str("Alpha one\nalpha two\nALPHA three\n");
    let hits = find_matches_in_rope(&rope, "alpha");
    assert_eq!(hits.len(), 3);

    let mut state = MdSearchState::new("alpha", Some("BETA"));
    state.refresh(&rope);
    assert_eq!(state.match_count(), 3);

    let (replaced, count) = replace_all_in_rope(&rope, "alpha", "BETA");
    assert_eq!(count, 3);
    assert_eq!(replaced, "BETA one\nBETA two\nBETA three\n");
}
