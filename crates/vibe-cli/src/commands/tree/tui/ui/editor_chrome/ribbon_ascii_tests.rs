#![deny(unsafe_code)]
use super::*;
#[test]
fn t0_ascii_chrome_on_every_tab_and_visible_font_at_64() {
    let theme = Theme::new(PaletteName::RosePine, Tier::T0);
    let glyphs = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
    let bundle = WorkspaceActionBundle::build();
    for (prose, line) in [(true, 1), (true, 2), (true, 3), (false, 0)] {
        let mut s = RibbonState::new(
            Ru,
            Full,
            &Editor(Ru, prose, true),
            CaretContext {
                line,
                ..Default::default()
            },
            &bundle,
        );
        s.toggles = RibbonToggleState {
            in_code_injection: false,
            is_dirty: true,
            size_locked: true,
            pressed_actions: vec![
                "style.normal".into(),
                "mode.live".into(),
                "toggle.marks".into(),
            ],
            active_lang: "Rust".into(),
            text_width: 78,
            clamped_width: Some(68),
        };
        for w in [64, 120, 240] {
            let h = if w == 64 { 24 } else { 36 };
            let p = plan(h, Full, RulerMode::Off, 0, 0, false, false);
            let area = Rect::new(0, 0, w, h);
            let mut buf = Buffer::empty(area);
            let view = fixture(area, &p, &theme, &glyphs, Ru, KeyTipsMode::OnEntry);
            for i in 0..s.tabs.len() {
                s.active_tab = i;
                view.draw(&mut s, &mut buf);
                let body = buf
                    .content
                    .iter()
                    .skip(w as usize)
                    .map(|c| c.symbol())
                    .collect::<String>();
                for cell in &buf.content {
                    assert!(
                        cell.symbol()
                            .chars()
                            .all(|c| matches!(c,' '..='~'|'А'..='я'|'ё'|'Ё')),
                        "{}: {body}",
                        cell.symbol()
                    );
                }
                match (s.tab().physical(), w) {
                    (Some('H'), 64) => {
                        for c in ["Ж", "К", "З"] {
                            assert!(body.contains(c), "{body}");
                        }
                    }
                    (Some('H'), 120) => {
                        assert!(body.contains("[Обычный]") && body.contains("[$]"), "{body}")
                    }
                    (Some('K'), 120) => assert!(body.contains("Rust v")),
                    (Some('L'), 240) => {
                        assert!(body.contains("< 78 (68) >") && body.contains("[=]"))
                    }
                    (Some('W'), 240) if prose => assert!(body.contains("[Живой]")),
                    _ => {}
                }
            }
        }
    }
}
