#![deny(unsafe_code)]
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::{HistoryEvent, HistorySink, NoopHistorySink, TextDocument};
use crate::commands::tree::tui::ui::editor::{
    encoding::{
        Eol, HARD_LIMIT_BYTES, OpenClass, PLAIN_THRESHOLD_BYTES, classify_open, decode_bytes,
        encode_text,
    },
    selection::{Selection, SelectionSet},
};

struct RecordingSink(Arc<Mutex<Vec<HistoryEvent>>>);

impl HistorySink for RecordingSink {
    fn record(&self, event: HistoryEvent) {
        self.0.lock().expect("lock").push(event);
    }
}

#[test]
fn encoding_round_trip_crlf_bom_latin1_and_open_classification() {
    let utf8_bom = b"\xEF\xBB\xBFhello\r\nworld\r\n";
    let (text, info, eol) = decode_bytes(utf8_bom);
    assert_eq!(text, "hello\nworld\n");
    assert!(info.has_bom);
    assert_eq!(eol, Eol::CrLf);
    assert_eq!(encode_text(&text, info, eol).unwrap(), utf8_bom);

    assert_eq!(classify_open(1024, b"plain text\n"), OpenClass::Full);
    assert_eq!(
        classify_open(PLAIN_THRESHOLD_BYTES + 1, b"plain text\n"),
        OpenClass::PlainOnly
    );
    assert_eq!(
        classify_open(HARD_LIMIT_BYTES + 1, b"plain text\n"),
        OpenClass::TooLarge {
            bytes: HARD_LIMIT_BYTES + 1
        }
    );
    assert_eq!(
        classify_open(64, b"\x00ELF\x01\x02\x00\x00"),
        OpenClass::Binary
    );
}

#[test]
fn selection_set_merges_overlaps_and_undo_redo_updates_rope_and_history_sink() {
    let merged = SelectionSet::from_selections(
        [
            Selection {
                anchor: 5,
                head: 10,
            },
            Selection {
                anchor: 8,
                head: 12,
            },
            Selection { anchor: 1, head: 3 },
        ],
        0,
    );
    assert_eq!(merged.len(), 2);
    let items: Vec<_> = merged.iter().collect();
    assert_eq!(items[0].range(), 1..3);
    assert_eq!(items[1].range(), 5..12);

    let mut doc = TextDocument::from_bytes(b"alpha\r\nbeta\r\n", Some(PathBuf::from("demo.txt")));
    assert_eq!(doc.eol(), Eol::CrLf);
    assert!(!doc.dirty());
    let initial_sha = doc.sha256_digest();

    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = RecordingSink(Arc::clone(&events));
    doc.notify_opened(&sink);

    let before = SelectionSet::point(6);
    let after = SelectionSet::point(12);
    let delta = doc.replace_range(6..10, "GAMMA!", before.clone(), after.clone(), "type");
    assert_eq!(delta.start_line, 1);
    assert_eq!(doc.line_text(1), "GAMMA!");
    assert!(doc.dirty());
    assert_ne!(doc.sha256_digest(), initial_sha);

    let (undo_delta, restored_sel) = doc.undo().expect("undo");
    assert_eq!(undo_delta.start_line, 1);
    assert_eq!(restored_sel, before);
    assert_eq!(doc.line_text(1), "beta");
    assert_eq!(doc.sha256_digest(), initial_sha);

    let (_, redo_sel) = doc.redo().expect("redo");
    assert_eq!(redo_sel, after);
    assert_eq!(doc.line_text(1), "GAMMA!");
    assert_eq!(doc.to_bytes().unwrap(), b"alpha\r\nGAMMA!\r\n");

    doc.mark_saved();
    doc.notify_saved(&sink);
    doc.notify_saved(&NoopHistorySink);
    assert!(!doc.dirty());
    let recorded = events.lock().expect("lock");
    assert_eq!(recorded.len(), 2);
    assert!(matches!(recorded[0], HistoryEvent::Opened { .. }));
    assert!(matches!(
        recorded[1],
        HistoryEvent::Saved { bytes: Some(_), .. }
    ));
}

#[test]
fn mixed_terminators_clamp_and_crlf_is_one_edit_step() {
    use super::super::{EditorCommand::*, TextEditorWidget};
    let mut widget = TextEditorWidget::from_str("a\r\nb\rc\n");
    for (line, expected) in ["a", "b", "c"].into_iter().enumerate() {
        let doc = widget.document();
        assert_eq!(doc.line_text(line), expected);
        assert_eq!(
            doc.line_col_to_char(line, usize::MAX),
            doc.line_to_char(line) + 1
        );
    }
    widget.execute(MoveLineEnd);
    widget.execute(MoveRight);
    assert_eq!(widget.position(0).line, 1);
    widget.execute(Backspace);
    assert_eq!(widget.document().to_bytes().unwrap(), b"ab\rc\n");
    widget.execute(Undo);
    assert_eq!(widget.document().to_bytes().unwrap(), b"a\r\nb\rc\n");
}
