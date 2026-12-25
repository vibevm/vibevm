use super::*;

struct Sample;
impl CellGridView for Sample {
    fn columns(&self) -> u16 {
        4
    }
    fn rows(&self) -> usize {
        2
    }
    fn cursor(&self) -> Option<(u16, usize)> {
        Some((1, 1))
    }
    fn fixed_size(&self) -> bool {
        true
    }
    fn scroll_offset(&self) -> (u16, usize) {
        (1, 1)
    }
    fn cell(&self, col: u16, y: usize) -> Option<GridCell<'_>> {
        assert_eq!(y, 1);
        assert!(matches!(col, 1 | 3));
        Some(GridCell {
            symbol: if col == 1 { "界" } else { "!" },
            style: Style::default()
                .fg(Color::Rgb(3, 4, 5))
                .bg(Color::Indexed(9)),
            hyperlink: (col == 1).then_some("link"),
        })
    }
}

fn check(b: &Buffer, tier: UiTier, expected: &str) {
    let mut text = String::new();
    for c in b.content() {
        if tier == UiTier::T0 {
            assert_eq!((c.fg, c.bg), (Color::Reset, Color::Reset));
        }
        text.push_str(c.symbol());
    }
    assert!(text.contains(expected), "missing {expected}");
}

#[test]
fn renders_primitives_t3_and_t0() {
    for tier in [UiTier::T3, UiTier::T0] {
        for (w, h) in [(120, 36), (66, 20), (90, 24), (36, 12)] {
            let a = Rect::new(0, 0, w, h);
            let mut b = Buffer::empty(a);
            b.set_style(a, Style::default().fg(Color::Rgb(1, 2, 3)));
            let pane = TerminalPane {
                tier,
                grid: &Sample,
            };
            let view = pane.viewport(a);
            assert_eq!(view, Rect::new((w - 3) / 2, (h - 1) / 2, 3, 1));
            let mut links = vec![];
            pane.render_with_hits(a, &mut b, |hit, url| links.push((hit, url)));
            assert_eq!(links, [(Rect::new(view.x, view.y, 2, 1), "link")]);
            let cell = &b[(view.x, view.y)];
            assert!(
                cell.modifier
                    .contains(Modifier::REVERSED | Modifier::UNDERLINED)
            );
            if tier == UiTier::T3 {
                assert_eq!((cell.fg, cell.bg), (Color::Rgb(3, 4, 5), Color::Indexed(9)));
            }
            check(&b, tier, "界");
            let window = WindowFrame {
                tier,
                active: true,
                title: "Shell",
                lock_badge: Some("[LOCK]"),
            };
            let hits = window.render_with_hits(a, &mut b);
            assert_eq!(
                [hits.close.x, hits.minimize.x, hits.menu_or_zoom.x],
                [2, 4, 6]
            );
            assert_eq!(hits.shadow_offset.is_some(), tier == UiTier::T3);
            assert_eq!(
                b[(0, 0)].symbol(),
                if tier == UiTier::T3 { "╭" } else { "┏" }
            );
            check(&b, tier, "Shell");
            check(&b, tier, "[LOCK]");
            let items = [RibbonItem {
                title: "File",
                icon: "F",
                key_tip: "1",
            }];
            for mode in [
                RibbonMode::AutoHide,
                RibbonMode::TabsOnly,
                RibbonMode::Expanded,
                RibbonMode::Compact,
            ] {
                let ribbon = Ribbon {
                    tier,
                    mode,
                    revealed: true,
                    show_tips: true,
                    tabs: &items,
                    active_tab: 0,
                    commands: &items,
                };
                if mode == RibbonMode::AutoHide {
                    let before = b.clone();
                    Ribbon {
                        revealed: false,
                        ..ribbon
                    }
                    .render(a, &mut b);
                    assert_eq!(before, b);
                }
                let hits = ribbon.render_with_hits(a, &mut b);
                assert_eq!(
                    hits.len(),
                    if matches!(mode, RibbonMode::Expanded | RibbonMode::AutoHide) {
                        2
                    } else {
                        1
                    }
                );
                check(&b, tier, " 1 F");
            }
            SlimBar {
                tier,
                session: "dev",
                desktops: &["one", "two"],
                current: 0,
                size_owner: "me",
                locked: true,
            }
            .render(a, &mut b);
            check(&b, tier, "[dev]");
            check(&b, tier, "!");
            Scrim { tier }.render(a, &mut b);
            check(&b, tier, "[dev]");
            if tier == UiTier::T3 {
                assert!(b[(0, 0)].modifier.contains(Modifier::DIM));
            }
            ModalFrame {
                tier,
                title: "Confirm",
            }
            .render(a, &mut b);
            check(&b, tier, "Confirm");
            HudToast {
                tier,
                message: "80x24",
            }
            .render(a, &mut b);
            check(&b, tier, "80x24");
            SearchPanel {
                tier,
                scopes: &["All"],
                scope: 0,
                query: "term",
                groups: &[SearchGroup {
                    title: "Windows",
                    items: &["terminal"],
                }],
                selected: Some((0, 0)),
                preview: "preview",
            }
            .render(a, &mut b);
            for text in ["All", "> term", "Windows", "terminal", "preview"] {
                check(&b, tier, text);
            }
            SettingsPage {
                tier,
                lang: crate::UiLang::Ru,
                categories: &["UI"],
                category: 0,
                options: &[("theme", "dark")],
                selected: 0,
                inspector: "palette",
                origin: "user",
            }
            .render(a, &mut b);
            for text in ["0 Настройки", "UI", "theme", "dark", "palette", "user"] {
                check(&b, tier, text);
            }
        }
    }
}
