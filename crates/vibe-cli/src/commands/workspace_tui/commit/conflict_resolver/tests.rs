#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, SyntaxToken, Tier};

fn modal() -> ConflictResolverModal {
    ConflictResolverModal::new(
        "demo.rs".into(),
        "main".into(),
        "topic".into(),
        vec![ResolverChunk {
            id: 0,
            kind: ResolverChunkKind::Conflict,
            resolved: false,
            ours: vec!["let old = 1;".into(), format!("{}old", "x ".repeat(50))],
            theirs: vec!["let new = 1;".into(), format!("{}new", "x ".repeat(50))],
            result: vec!["let mid = 1;".into(), format!("{}mid", "x ".repeat(50))],
        }],
    )
}
fn draw(m: &ConflictResolverModal, t: &Theme, lang: UiLang, w: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, if w == 120 { 36 } else { 24 }));
    m.draw(b.area, &mut b, t, lang);
    b
}
fn line(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
fn key(m: &mut ConflictResolverModal, k: K) {
    m.handle_key(KeyEvent::new(k, M::NONE), UiLang::En);
}
#[test]
fn responsive_panes_signs_and_edges() {
    for tier in [Tier::T3, Tier::T0] {
        let t = Theme::new(PaletteName::MisanthropicDark, tier);
        for lang in [UiLang::En, UiLang::Ru] {
            for w in [120, 84, 64, 56] {
                let mut m = modal();
                let layouts: &[&str] = match w {
                    120 => &["-!+"],
                    56 => &["!", "+", "-"],
                    _ => &["!-", "!+"],
                };
                for signs in layouts {
                    let b = draw(&m, &t, lang, w);
                    let y = (0..b.area.height)
                        .find(|&y| line(&b, y).contains("let "))
                        .unwrap();
                    let width = w / signs.len() as u16;
                    for (i, s) in signs.chars().enumerate() {
                        let x = i as u16 * width + 1;
                        assert_eq!(b[(x, y)].symbol(), s.to_string(), "{}", line(&b, y));
                        assert_eq!(b[(x, y + 1)].symbol(), s.to_string());
                        assert_eq!(
                            b[(x + width - 3, y + 1)].symbol(),
                            if tier == Tier::T0 { "*" } else { "»" },
                            "{}",
                            line(&b, y + 1)
                        );
                    }
                    assert!(
                        line(&b, b.area.height - 1).ends_with(lang.tr("?: Help", "?: Справка"))
                    );
                    if tier == Tier::T0 && w == 120 {
                        let code = line(&b, y);
                        for word in ["[-old-]", "{+mid+}", "{+new+}"] {
                            assert!(code.contains(word), "{code}");
                        }
                    }
                    key(&mut m, if w == 56 { K::Tab } else { K::Char('s') });
                }
            }
        }
    }
}
#[test]
fn result_uses_conflict_syntax_and_word_roles() {
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut m = modal();
    let b = draw(&m, &t, UiLang::En, 120);
    let y = (0..36).find(|&y| line(&b, y).contains("let mid")).unwrap();
    assert_eq!(Some(b[(41, y)].fg), t.diff_conflict_sign().fg);
    assert_eq!(b[(52, y)].bg, t.diff_conflict_bg());
    assert_eq!(
        Some(b[(52, y)].fg),
        t.diff_syntax_style(SyntaxToken::Keyword).fg
    );
    assert_eq!(Some(b[(56, y)].bg), t.diff_word_added().bg);
    key(&mut m, K::Char('e'));
    key(&mut m, K::End);
    key(&mut m, K::Char(' '));
    key(&mut m, K::Char('7'));
    key(&mut m, K::Esc);
    let b = draw(&m, &t, UiLang::En, 120);
    let y = (0..36).find(|&y| line(&b, y).contains("let mid")).unwrap();
    assert_eq!(b[(41, y)].symbol(), "+");
    assert_eq!(b[(47, y)].bg, t.diff_added_bg());
    assert!(matches!(
        m.handle_key(KeyEvent::new(K::Char('s'), M::CONTROL), UiLang::En),
        ResolverAction::SaveResolved(_)
    ));
}
