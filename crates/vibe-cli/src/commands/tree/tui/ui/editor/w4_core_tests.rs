#![deny(unsafe_code)]
use std::path::PathBuf;

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use ropey::Rope;

use super::{
    EditorCommand, EditorPosition, KeyStroke, Keymap, MarginMarker,
    minimap::{
        MinimapCapabilities, MinimapConfig, MinimapProvider, MinimapStyle, MinimapWidth,
        effective_minimap_style,
    },
    nav_stack::{NavLocation, NavigationStack},
    right_margin::RightMarginProvider,
    search::{SearchOptions, find_all, find_next, find_prev, replace_all},
};
use crate::commands::tree::tui::theme::{PaletteName, Role, Theme, Tier};

#[test]
fn minimap_defaults_to_braille_applies_fallbacks_and_renders_all_styles() {
    assert_eq!(MinimapStyle::default(), MinimapStyle::Braille);

    // Narrow viewport (< 110 cols) falls back to Overview.
    assert_eq!(
        effective_minimap_style(
            MinimapStyle::Braille,
            MinimapCapabilities {
                area_width: 90,
                supports_braille: true,
                tier: Tier::T3,
            }
        ),
        MinimapStyle::Overview
    );
    // Wide viewport without Braille glyph support falls back to HalfBlock.
    assert_eq!(
        effective_minimap_style(
            MinimapStyle::Braille,
            MinimapCapabilities {
                area_width: 140,
                supports_braille: false,
                tier: Tier::T3,
            }
        ),
        MinimapStyle::HalfBlock
    );
    // T0 monochrome falls back to Overview with strictly ASCII glyphs.
    assert_eq!(
        effective_minimap_style(
            MinimapStyle::Braille,
            MinimapCapabilities {
                area_width: 140,
                supports_braille: true,
                tier: Tier::T0,
            }
        ),
        MinimapStyle::Overview
    );

    let mut text = String::new();
    for i in 0..80 {
        text.push_str(&format!("fn item_{i}(x: usize) -> usize {{ x + {i} }}\n"));
    }
    let rope = Rope::from_str(&text);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let braille = MinimapProvider::new(
        rope.clone(),
        MinimapConfig {
            style: MinimapStyle::Braille,
            width: MinimapWidth::Normal,
            visible: true,
            capabilities: MinimapCapabilities {
                area_width: 140,
                supports_braille: true,
                tier: Tier::T3,
            },
        },
    );
    assert!(braille.width(&t3) >= 6);
    let area = Rect::new(0, 0, braille.width(&t3), 16);
    let mut buf = Buffer::empty(area);
    braille.render_column(
        area,
        80,
        10,
        20,
        &[MarginMarker {
            kind: crate::commands::tree::tui::ui::editor::right_margin::MarkKind::Match,
            line: 40,
            role: Role::Accent,
        }],
        &t3,
        &mut buf,
    );
    assert!(area.positions().any(|p| {
        buf[p]
            .symbol()
            .chars()
            .any(|c| ('\u{2800}'..='\u{28FF}').contains(&c))
    }));
    assert!(braille.row_for_click(0, area, 80) < braille.row_for_click(15, area, 80));

    let ascii = MinimapProvider::new(
        rope,
        MinimapConfig {
            style: MinimapStyle::Braille,
            width: MinimapWidth::Normal,
            visible: true,
            capabilities: MinimapCapabilities {
                area_width: 140,
                supports_braille: true,
                tier: Tier::T0,
            },
        },
    );
    let area_t0 = Rect::new(0, 0, ascii.width(&t0), 12);
    let mut buf_t0 = Buffer::empty(area_t0);
    ascii.render_column(area_t0, 80, 0, 12, &[], &t0, &mut buf_t0);
    for pos in area_t0.positions() {
        assert!(buf_t0[pos].symbol().is_ascii());
    }

    let hidden = MinimapProvider::new(
        Rope::from_str("a\n"),
        MinimapConfig {
            visible: false,
            ..MinimapConfig::default()
        },
    );
    assert_eq!(hidden.width(&t3), 0);
}

#[test]
fn streaming_regex_search_replace_nav_stack_and_minimap_hotkey_work() {
    let rope = Rope::from_str("alpha 10\nbeta 20\nALPHA 30\n");
    let literal = SearchOptions {
        regex: false,
        case_sensitive: false,
    };
    let matches = find_all(&rope, "alpha", literal).expect("search");
    assert_eq!(matches, vec![0..5, 17..22]);
    assert_eq!(
        find_next(&rope, "alpha", 6, literal).expect("next"),
        Some(17..22)
    );
    assert_eq!(
        find_prev(&rope, "alpha", 16, literal).expect("prev"),
        Some(0..5)
    );

    let rx = SearchOptions {
        regex: true,
        case_sensitive: true,
    };
    let (replaced, count) = replace_all(&rope, r"\d+", "NUM", rx).expect("replace");
    assert_eq!(count, 3);
    assert_eq!(replaced, "alpha NUM\nbeta NUM\nALPHA NUM\n");

    let mut stack = NavigationStack::new(16);
    let loc_a = NavLocation {
        path: PathBuf::from("a.rs"),
        position: EditorPosition {
            line: 10,
            col: 2,
            scroll_top: 4,
            view_mode: 0,
        },
    };
    let loc_b = NavLocation {
        path: PathBuf::from("b.rs"),
        position: EditorPosition {
            line: 25,
            col: 0,
            scroll_top: 12,
            view_mode: 0,
        },
    };
    stack.push(loc_a.clone());
    stack.push(loc_a.clone()); // consecutive duplicate ignored
    assert_eq!(stack.len(), 1);
    assert_eq!(stack.back(loc_b.clone()), Some(loc_a.clone()));
    assert!(stack.can_forward());
    assert_eq!(stack.forward(loc_a), Some(loc_b));

    let map = Keymap::default_editor();
    assert_eq!(
        map.resolve(KeyStroke {
            code: KeyCode::Char('v'),
            modifiers: KeyModifiers::ALT,
        }),
        Some(EditorCommand::ToggleMinimap)
    );
    assert!(map.shortcut_label(EditorCommand::ToggleMinimap).is_some());
}
