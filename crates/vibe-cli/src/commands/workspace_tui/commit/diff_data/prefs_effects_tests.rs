#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-EDITOR-DIFF-WORD-WRAP
#[test]
fn reflow() {
    World::run(|w| {
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        use ratatui_core::{buffer::Buffer, layout::Rect};
        w.git(&["init", "-q"]);
        let file = w.0.join("a.txt");
        std::fs::write(&file, "baseline\n").unwrap();
        w.git(&["add", "a.txt"]);
        w.git(&[
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.test",
            "commit",
            "-qm",
            "base",
        ]);
        std::fs::write(file, format!("{}TAIL\n", "word ".repeat(39))).unwrap();
        for on in [true, false] {
            w.set("editor.diff_word_wrap", on);
            let Reply::Diff(_, _, diff) = load(
                &w.0,
                None,
                "a.txt".into(),
                None,
                false,
                Default::default(),
                true,
                true,
            )
            .unwrap() else {
                panic!()
            };
            let mut state = CommitScreenState::default();
            state.diff = Some(diff);
            let area = Rect::new(0, 0, 80, 30);
            let mut buf = Buffer::empty(area);
            state.draw_diff(
                area,
                &mut buf,
                &Theme::new(PaletteName::MisanthropicDark, Tier::T3),
                UiLang::En,
                false,
            );
            let frame: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert_eq!(frame.contains("TAIL"), on, "{frame}");
        }
    })
}
