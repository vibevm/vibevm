use ropey::Rope;
use smallvec::SmallVec;

use super::FenceStateIndex;
use crate::commands::tree::tui::{
    theme::Theme,
    ui::{
        editor::{
            DecorationProvider, DecorationSpan, EditDelta, RevealPolicy, VirtualRowProjection,
            wrap::{LaidOutLine, WrapMode},
        },
        markdown_editor::{
            decorations::MarkdownDecorationProvider,
            images::{ImageCache, ImageIndex},
        },
    },
};

#[test]
fn fence_index_tracks_code_blocks_and_updates_on_delta() {
    let mut rope = Rope::from_str("intro\n```rust\nlet x = 1;\n```\noutro\n");
    let mut idx = FenceStateIndex::from_rope(&rope);
    assert_eq!(idx.fence_before(0), None);
    assert_eq!(idx.fence_before(1), None);
    assert_eq!(idx.fence_before(2), Some(('`', 3)));
    assert_eq!(idx.fence_before(3), Some(('`', 3)));
    assert_eq!(idx.fence_before(4), None);

    // Removing the closing fence line opens the fence for line 3 ("outro").
    let start = rope.line_to_char(3);
    let end = rope.line_to_char(4);
    rope.remove(start..end);
    idx.update_delta(
        &rope,
        EditDelta {
            start_line: 3,
            old_end_line: 4,
            new_end_line: 3,
            char_start: start,
            old_char_len: end - start,
            new_char_len: 0,
        },
    );
    assert_eq!(idx.fence_before(3), Some(('`', 3)));
}

#[test]
fn markdown_decoration_provider_conceals_inline_and_image_index_builds_projection() {
    let rope = Rope::from_str("# Title\n[docs](https://v) **bold** ||hid||\n![pic](a.png)\n");
    let fences = FenceStateIndex::from_rope(&rope);
    let theme = Theme::default();
    let provider = MarkdownDecorationProvider::new(fences.clone(), false);

    // Line 0: `# ` concealed when cursor is away.
    let mut s0: SmallVec<[DecorationSpan; 8]> = SmallVec::new();
    provider.decorate_line(&rope, 0, &theme, &mut s0);
    let lo0 = LaidOutLine::build(
        "# Title",
        &s0,
        RevealPolicy::Cursor,
        &[],
        WrapMode::Char,
        60,
        2,
        theme.text(),
    );
    let text0: String = lo0.rows[0]
        .cells
        .iter()
        .map(|c| c.grapheme.as_str())
        .collect();
    assert_eq!(text0, "Title");

    // Line 1: link, bold and spoiler collapse when cursor is away and reveal when cursor enters.
    let mut s1: SmallVec<[DecorationSpan; 8]> = SmallVec::new();
    provider.decorate_line(&rope, 1, &theme, &mut s1);
    let collapsed = LaidOutLine::build(
        "[docs](https://v) **bold** ||hid||",
        &s1,
        RevealPolicy::Cursor,
        &[],
        WrapMode::Char,
        80,
        2,
        theme.text(),
    );
    let collapsed_text: String = collapsed.rows[0]
        .cells
        .iter()
        .map(|c| c.grapheme.as_str())
        .collect();
    assert!(collapsed_text.contains("docs ↗"));
    assert!(collapsed_text.contains("bold"));
    assert!(!collapsed_text.contains("**"));
    assert!(collapsed_text.contains("▒▒▒"));

    // Image index discovers `![pic](a.png)` on line 2 and builds BlockRow projection.
    let img_idx = ImageIndex::from_rope(&rope, &fences);
    assert_eq!(img_idx.images_on_line(2).len(), 1);
    let proj = img_idx.build_projection(rope.len_lines(), &ImageCache::default(), 60, false);
    assert!(proj.total_rows(rope.len_lines()) > rope.len_lines());
}
