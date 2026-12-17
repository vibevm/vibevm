use ratatui_core::style::{Color, Modifier, Style};
use smallvec::SmallVec;

use super::LineLayoutCache;
use crate::commands::tree::tui::{
    theme::Theme,
    ui::editor::{
        EditDelta,
        decorations::{
            DecorationAction, DecorationKind, DecorationProvider, DecorationRegistry,
            DecorationSpan, DiagnosticSeverity, RevealPolicy,
        },
        wrap::{LaidOutLine, WrapMode},
    },
};

struct MockMarkdownProvider;

impl DecorationProvider for MockMarkdownProvider {
    fn decorate_line(
        &self,
        rope: &ropey::Rope,
        line: usize,
        _theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        let text = rope.line(line).to_string();
        if text.starts_with("[docs](https://v)") {
            // Conceal leading `[` and trailing `](https://v)` unless cursor touches 0..17,
            // and replace `](https://v)` with ` ↗` when collapsed.
            out.push(DecorationSpan {
                char_range: 0..1,
                kind: DecorationKind::Conceal,
                priority: 10,
                reveal_range: Some(0..17),
                action: Some(DecorationAction::Jump {
                    target: "https://v".into(),
                }),
                diagnostic: None,
            });
            out.push(DecorationSpan {
                char_range: 5..17,
                kind: DecorationKind::Replace {
                    text: " ↗".into(),
                    style: Style::new().fg(Color::Cyan),
                },
                priority: 10,
                reveal_range: Some(0..17),
                action: Some(DecorationAction::Jump {
                    target: "https://v".into(),
                }),
                diagnostic: None,
            });
        }
    }
}

struct MockDiagnosticProvider;

impl DecorationProvider for MockDiagnosticProvider {
    fn decorate_line(
        &self,
        _rope: &ropey::Rope,
        _line: usize,
        _theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        out.push(DecorationSpan {
            char_range: 1..5,
            kind: DecorationKind::Style(Style::new().add_modifier(Modifier::UNDERLINED)),
            priority: 20,
            reveal_range: None,
            action: None,
            diagnostic: Some(DiagnosticSeverity::Warning),
        });
    }
}

#[test]
fn conceal_and_replace_reveal_on_cursor_and_map_raw_to_visual_cleanly() {
    let rope = ropey::Rope::from_str("[docs](https://v) tail\n");
    let theme = Theme::default();
    let mut registry = DecorationRegistry::default();
    registry.push(Box::new(MockMarkdownProvider));
    registry.push(Box::new(MockDiagnosticProvider));
    let spans = registry.collect_line(&rope, 0, &theme);
    assert_eq!(spans.len(), 3);

    // Cursor outside 0..17 (at char 20): link is collapsed to "docs ↗ tail".
    let collapsed = LaidOutLine::build(
        "[docs](https://v) tail",
        &spans,
        RevealPolicy::Cursor,
        &[20..20],
        WrapMode::None,
        80,
        4,
        Style::default(),
    );
    let rendered_collapsed: String = collapsed.rows[0]
        .cells
        .iter()
        .map(|c| c.grapheme.as_str())
        .collect();
    assert_eq!(rendered_collapsed, "docs ↗ tail");
    // Raw char 1 ('d') sits at visual col 0; clicking col 0 maps back to raw char 1.
    assert_eq!(collapsed.raw_to_visual(1), (0, 0));
    assert_eq!(collapsed.visual_to_raw(0, 0), 1);

    // Cursor inside 0..17 (at char 3): raw source "[docs](https://v) tail" is revealed.
    let revealed = LaidOutLine::build(
        "[docs](https://v) tail",
        &spans,
        RevealPolicy::Cursor,
        &[3..3],
        WrapMode::None,
        80,
        4,
        Style::default(),
    );
    let rendered_revealed: String = revealed.rows[0]
        .cells
        .iter()
        .map(|c| c.grapheme.as_str())
        .collect();
    assert_eq!(rendered_revealed, "[docs](https://v) tail");
    assert_eq!(revealed.raw_to_visual(3), (0, 3));
    assert_eq!(revealed.visual_to_raw(0, 3), 3);

    // NeverReveal keeps collapsed even when cursor is inside 0..17 (Reading / Split preview).
    let never = LaidOutLine::build(
        "[docs](https://v) tail",
        &spans,
        RevealPolicy::NeverReveal,
        &[3..3],
        WrapMode::None,
        80,
        4,
        Style::default(),
    );
    let rendered_never: String = never.rows[0]
        .cells
        .iter()
        .map(|c| c.grapheme.as_str())
        .collect();
    assert_eq!(rendered_never, "docs ↗ tail");
}

#[test]
fn layout_cache_wraps_unicode_and_is_viewport_bounded_on_large_rope() {
    let mut big = String::with_capacity(500_000);
    for i in 0..10_000 {
        big.push_str(&format!("line-{i:05} 日本語 🚀 text\n"));
    }
    let rope = ropey::Rope::from_str(&big);
    let mut cache = LineLayoutCache::new(256);
    cache.reset_frame_stats();
    for line in 4000..4030 {
        let lo = cache.get_or_layout(
            &rope,
            line,
            &[],
            RevealPolicy::AlwaysRevealed,
            &[],
            WrapMode::Word,
            18,
            4,
            Style::default(),
        );
        assert!(lo.rows.len() >= 2);
    }
    assert_eq!(cache.wrap_calls_last_frame(), 30);

    // Second frame over same viewport hits cache (0 wrap calls).
    cache.reset_frame_stats();
    for line in 4000..4030 {
        let _ = cache.get_or_layout(
            &rope,
            line,
            &[],
            RevealPolicy::AlwaysRevealed,
            &[],
            WrapMode::Word,
            18,
            4,
            Style::default(),
        );
    }
    assert_eq!(cache.wrap_calls_last_frame(), 0);

    // Invalidating 1 line (e.g., cursor reveal toggle) re-lays out ONLY that 1 line.
    cache.invalidate_line(4010);
    cache.invalidate_delta(EditDelta {
        start_line: 4010,
        old_end_line: 4010,
        new_end_line: 4010,
        char_start: 0,
        old_char_len: 1,
        new_char_len: 1,
    });
    cache.reset_frame_stats();
    for line in 4000..4030 {
        let _ = cache.get_or_layout(
            &rope,
            line,
            &[],
            RevealPolicy::AlwaysRevealed,
            &[],
            WrapMode::Word,
            18,
            4,
            Style::default(),
        );
    }
    assert_eq!(cache.wrap_calls_last_frame(), 1);
}
