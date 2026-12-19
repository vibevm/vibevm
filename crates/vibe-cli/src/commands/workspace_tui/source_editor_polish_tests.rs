#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use ropey::Rope;

use super::{SourceEditor, SourceEditorOutcome};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::ui_prefs::{EditorPrefs, MinimapStylePref, MinimapWidthPref},
        theme::{PaletteName, Theme, Tier},
        ui::editor::{
            EditorCommand, KeyStroke, Keymap, MinimapCapabilities, MinimapConfig, MinimapProvider,
            MinimapStyle, MinimapWidth, RightMarginProvider,
        },
    },
};

#[test]
fn minimap_compresses_120_cols_and_distinguishes_text_after_col_20() {
    let short_line = "fn alpha_func(x: u32)\n".repeat(4);
    let long_line =
        "fn alpha_func(x: u32) -> Result<Vec<String>, Error> { compute_more_value(x) }\n".repeat(4);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);

    for style in [MinimapStyle::Braille, MinimapStyle::HalfBlock] {
        let cfg = MinimapConfig {
            style,
            width: MinimapWidth::Normal,
            visible: true,
            capabilities: MinimapCapabilities {
                area_width: 120,
                supports_braille: true,
                tier: Tier::T3,
            },
        };
        let p1 = MinimapProvider::new(Rope::from_str(&short_line), cfg);
        let p2 = MinimapProvider::new(Rope::from_str(&long_line), cfg);
        let area = Rect::new(0, 0, p1.width(&t3), 4);
        let mut b1 = Buffer::empty(area);
        let mut b2 = Buffer::empty(area);
        p1.render_column(area, 4, 0, 4, &[], &t3, &mut b1);
        p2.render_column(area, 4, 0, 4, &[], &t3, &mut b2);
        let s1: String = (0..area.width).map(|x| b1[(x, 0)].symbol()).collect();
        let s2: String = (0..area.width).map(|x| b2[(x, 0)].symbol()).collect();
        assert_ne!(
            s1, s2,
            "{style:?} minimap must distinguish lines that differ only after column 20"
        );
    }
}

#[test]
fn source_editor_unified_keys_surface_fill_chrome_and_f9_menu_scrim() {
    // Unified editor keymap: F2 Save, F7 Find, Ctrl+R Replace, no Ctrl+H Replace.
    let map = Keymap::default_editor();
    assert_eq!(
        map.resolve(KeyStroke {
            code: K::F(2),
            modifiers: M::NONE,
        }),
        Some(EditorCommand::Save)
    );
    assert_eq!(
        map.resolve(KeyStroke {
            code: K::F(7),
            modifiers: M::NONE,
        }),
        Some(EditorCommand::Find)
    );
    assert_eq!(
        map.resolve(KeyStroke {
            code: K::Char('r'),
            modifiers: M::CONTROL,
        }),
        Some(EditorCommand::Replace)
    );
    assert_ne!(
        map.resolve(KeyStroke {
            code: K::Char('h'),
            modifiers: M::CONTROL,
        }),
        Some(EditorCommand::Replace)
    );

    let mut ed = SourceEditor::from_text(
        "fn main() {\n    println!(\"hi\");\n}\n",
        "src/main.rs",
        UiLang::En,
        EditorPrefs {
            minimap_style: MinimapStylePref::Braille,
            minimap_width: MinimapWidthPref::Normal,
            minimap_visible: true,
            prefer_external: false,
            column_width: 78,
            zen_focus_dim: false,
            page: Default::default(),
        },
        false,
    );

    // F2 requests Save directly (matching MarkdownEditor).
    assert_eq!(
        ed.handle_key(KeyEvent::new(K::F(2), M::NONE)),
        SourceEditorOutcome::Save
    );

    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 120, 30);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &t3);

    // Surface is filled (no Color::Reset background holes) so scrim works cleanly.
    for y in 0..area.height {
        for x in 0..area.width {
            assert_ne!(
                buf[(x, y)].bg,
                Color::Reset,
                "cell ({x},{y}) had Color::Reset bg"
            );
        }
    }
    let all_text: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_text.contains("src/main.rs"));
    assert!(all_text.contains("Save") && all_text.contains("Find") && all_text.contains("Menu"));

    // F9 opens actions menu with modal_surface background (not Base #141413) and no '>' on T3.
    let _ = ed.handle_key(KeyEvent::new(K::F(9), M::NONE));
    let mut menu_buf = Buffer::empty(area);
    ed.render(area, &mut menu_buf, &t3);
    let menu_text: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| menu_buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(menu_text.contains("Minimap") && menu_text.contains("Alt+V"));
    assert!(
        !menu_text.contains("> Save"),
        "T3 menu must use full-width selection highlight, not '>' marker"
    );
}
