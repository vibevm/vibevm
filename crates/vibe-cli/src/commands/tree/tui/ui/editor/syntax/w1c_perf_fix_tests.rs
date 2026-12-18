#![deny(unsafe_code)]
use std::path::Path;
use std::time::{Duration, Instant};

use super::{LanguageRegistry, SyntaxSession};
use crate::commands::tree::tui::ui::editor::{OpenClass, SelectionSet, TextDocument};

fn wait_for_version(session: &mut SyntaxSession, version: u64) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        session.poll_replies();
        if session.cached_version() == Some(version) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn provisional_remap_preserves_sampled_minimap_tokens_across_line_stable_and_newline_edits() {
    let src = concat!(
        "fn alpha() -> usize {\n",
        "    let x = 42;\n",
        "    x + 1\n",
        "}\n",
        "fn beta() -> bool { true }\n",
    );
    let mut doc = TextDocument::from_str(src, Some(Path::new("perf.rs").to_path_buf()));
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
    session.attach(&doc, OpenClass::Full, src.len(), 0..5);
    assert!(wait_for_version(&mut session, doc.version()));

    let before = session
        .sampled_line_tokens()
        .expect("converged parse must populate sampled minimap tokens");
    assert_eq!(before.lines, doc.len_lines());
    assert!(before.token_for_line(0).is_some());

    // Line-stable edit: sampled tokens stay non-empty and pointer-identical before worker reply.
    let _ = doc.replace_range(
        34..34,
        "0",
        SelectionSet::point(34),
        SelectionSet::point(35),
        "insert digit",
    );
    session.on_document_edited(&doc, 0..5);
    let after_same = session
        .sampled_line_tokens()
        .expect("line-stable provisional remap must keep sampled minimap tokens");
    assert_eq!(after_same.lines, doc.len_lines());
    assert!(std::sync::Arc::ptr_eq(&before, &after_same));
    assert!(wait_for_version(&mut session, doc.version()));

    // Newline insertion: sampled tokens stay non-empty and shift to new line count before reply.
    let _ = doc.replace_range(
        0..0,
        "// top\n",
        SelectionSet::point(0),
        SelectionSet::point(7),
        "insert line",
    );
    session.on_document_edited(&doc, 0..6);
    let after_newline = session
        .sampled_line_tokens()
        .expect("newline provisional remap must keep sampled minimap tokens");
    assert_eq!(after_newline.lines, doc.len_lines());
    assert_eq!(after_newline.segments(1), before.segments(0));
}
