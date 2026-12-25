#![deny(unsafe_code)]
use super::*;
use crate::{
    input::LeaderKey,
    shell::desktop::{dock, ribbon},
};
use ratatui_core::style::{Color, Modifier, Style};
use search::{Intent, Scope, Search};
use vibe_tui_kit::{
    UiLang::{En, Ru},
    UiTier::T3,
    theme::palette::{BG, TXT},
};

fn options(l: UiLang) -> Vec<search::Item> {
    let mut items = vec![];
    search::options(
        &mut items,
        l,
        settings::Preview {
            leader: LeaderKey::CtrlB,
            ribbon: RibbonMode::Expanded,
            dock: settings::DockMode::Always,
            tier: T3,
            reduce_motion: false,
            theme: settings::Appearance::Dark,
            mouse: true,
            slim: false,
            broadcast: false,
        },
    );
    items
}
fn blank() -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    b.set_style(b.area, Style::default().bg(BG).fg(TXT));
    b
}
fn text(b: &Buffer) -> String {
    b.content
        .chunks(b.area.width as usize)
        .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn search_destinations() {
    let items = options(Ru);
    for (query, expected) in [
        ("Меню окна", A::GreenMenu(WindowId(0))),
        ("Стол по номеру", A::RibbonAction("select-desktop")),
        ("Выбрать стол", A::RibbonAction("select-desktop")),
        ("Переместить окно", A::RibbonAction("move-window")),
    ] {
        let mut search = Search::default();
        search.set(Scope::Commands, query, &items, Ru);
        let Some(Intent::Command(action)) = search.activate() else {
            panic!("{query}")
        };
        assert_eq!(action, expected);
        let mut v = Views::default();
        let mut out = Pending::default();
        v.action(action, &mut out);
        assert_eq!(v.open_green_menu, matches!(expected, A::GreenMenu(_)));
        assert_eq!(
            v.enter_move_table,
            expected == A::RibbonAction("move-window")
        );
        assert_eq!(
            v.page,
            if expected == A::RibbonAction("select-desktop") {
                "desktop-picker"
            } else {
                ""
            }
        );
        assert!(out.script.is_none());
    }
    let mut v = Views::default();
    assert_eq!(v.desktop_choice(Some(K::Down), 3), None);
    assert_eq!(v.desktop_choice(Some(K::Enter), 3), Some(1));
    v.desktop_choice(Some(K::Up), 3);
    assert_eq!(v.desktop_choice(Some(K::Enter), 3), Some(0));
    assert_eq!(v.desktop_choice(Some(K::Char('9')), 9), Some(8));
    assert_eq!(v.desktop_choice(Some(K::Char('4')), 3), None);
}
#[test]
fn localized_results_and_launch_footer() {
    for l in [En, Ru] {
        let items = options(l);
        let mut s = Search::default();
        for item in &items {
            s.set(Scope::All, "", std::slice::from_ref(item), l);
            let rendered = text(&s.surface(120, 36, T3, l).cells).to_lowercase();
            assert!(
                !rendered.contains("pane") && !rendered.contains("панел"),
                "{rendered}"
            );
        }
        for name in [
            "Dock",
            l.tr("Leader", "Клавиша входа"),
            l.tr("Reduce motion", "Меньше движения"),
            l.tr("Slim bar", "Тонкая строка"),
            l.tr("Broadcast", "Ввод во все окна"),
            l.tr("Search everywhere", "Поиск везде"),
        ] {
            assert!(
                items
                    .iter()
                    .any(|i| i.name.split('\t').next() == Some(name)),
                "{name}"
            );
        }
        s.set(Scope::Launch, "", &[], l);
        let rendered = text(&s.surface(120, 36, T3, l).cells);
        assert!(
            rendered
                .lines()
                .any(|line| line.trim_matches([' ', '│']) == l.tr("show all", "показать все")),
            "{rendered}"
        );
    }
}
fn pinned(tab: char, action: &str) -> ribbon::RibbonView {
    ribbon::ribbon_with_tooltip(
        blank().area,
        T3,
        Ru,
        RibbonMode::Expanded,
        false,
        tab,
        LeaderKey::CtrlB,
        Some(action),
    )
    .unwrap()
}
#[test]
fn tips_and_shortcuts() {
    for l in [En, Ru] {
        let mut seen = std::collections::HashSet::new();
        for (_, tab) in ribbon::tab_labels(l) {
            assert!(seen.insert(tab));
        }
        let mut keys = std::collections::HashSet::new();
        for tip in ribbon::key_tips(l) {
            assert!(keys.insert((tip.tab, tip.key)));
        }
        for (leader, prefix) in [(LeaderKey::CtrlB, "Ctrl+B"), (LeaderKey::F12, "F12")] {
            for (id, suffix) in [
                ("new-desktop", "c"),
                ("new-window", l.tr("W n", "О n")),
                ("settings", l.tr("T", "Н")),
            ] {
                assert_eq!(
                    ribbon::commands(l, leader).find(|e| e.0 == id).unwrap().2,
                    format!("{prefix} {suffix}")
                );
            }
        }
    }
    for (tab, id, label) in [
        ('С', "new-desktop", "Новый стол · Ctrl+B c"),
        ('О', "new-window", "Новое окно · Ctrl+B О n"),
        ('Н', "settings", "Быстрые настройки · Ctrl+B Н"),
    ] {
        let view = pinned(tab, id);
        assert_eq!(view.surface.rect.height, 3);
        let row = text(&view.surface.cells);
        assert!(
            row.contains(label) && row.contains("Поиск везде") && row.contains(" Н "),
            "{row}"
        );
    }
    let en_view = ribbon::ribbon_with_tooltip(
        blank().area,
        T3,
        En,
        RibbonMode::Expanded,
        false,
        'T',
        LeaderKey::CtrlB,
        Some("settings"),
    )
    .unwrap();
    assert_eq!(en_view.surface.rect.height, 3);
    let en_row = text(&en_view.surface.cells);
    assert!(
        en_row.contains("Quick settings · Ctrl+B T")
            && en_row.contains("Search everywhere")
            && en_row.contains(" T "),
        "{en_row}"
    );
    if let Some(dir) = std::env::var_os("VMX_C8_FRAMES_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = blank();
        en_view.paint(&mut b, T3);
        std::fs::write(dir.join("01-ribbon-quick-settings-en-T3.ansi"), ansi(&b)).unwrap();
    }
}
fn dock_view() -> dock::DockView {
    let mut a = wm::ArrangementIntention::new(wm::DesktopIntention::Floating(Default::default()));
    a.minimized.push(wm::MinimizedEntry {
        id: 1,
        anchor: wm::RestoreAnchor::Grid { slot: 0 },
    });
    dock::dock_with_badges(
        blank().area,
        T3,
        Ru,
        &a,
        dock::DockVisibility::Always,
        false,
        |_| {
            (
                dock::DockItem {
                    icon: "□",
                    title: "Сборка",
                    activity: true,
                },
                dock::Badges {
                    bell: true,
                    exit_code: None,
                },
            )
        },
    )
    .unwrap()
}
#[test]
fn both_indicators() {
    assert!(text(&dock_view().surface.cells).contains("●  !"));
}

fn ansi(b: &Buffer) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for row in b.content.chunks(120) {
        let mut prev = None;
        for c in row {
            let style = (c.fg, c.bg, c.modifier);
            if prev != Some(style) {
                out.push_str("\x1b[0m");
                for (code, color) in [(38, c.fg), (48, c.bg)] {
                    if let Color::Rgb(r, g, b) = color {
                        write!(out, "\x1b[{code};2;{r};{g};{b}m").unwrap();
                    }
                }
                if c.modifier.contains(Modifier::BOLD) {
                    out.push_str("\x1b[1m");
                }
                prev = Some(style);
            }
            out.push_str(c.symbol());
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
#[test]
fn capture_frames() {
    let Some(dir) = std::env::var_os("VMX_C5_FRAMES_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, b: &Buffer| {
        std::fs::write(dir.join(format!("{name}-ru-T3.ansi")), ansi(b)).unwrap()
    };
    let mut items = options(Ru);
    let mut s = Search::default();
    let mut b = blank();
    ribbon::ribbon(b.area, T3, Ru, RibbonMode::Expanded, false, 'О')
        .unwrap()
        .paint(&mut b, T3);
    b.merge(&dock_view().surface.cells);
    s.set(Scope::All, "", &items, Ru);
    for _ in 1..items.len() {
        s.step(1);
    }
    save("04-search-okno", &s.compose(b.clone(), T3, Ru));
    items.retain(|i| {
        matches!(
            i.intent,
            Intent::Command(A::RibbonAction("new-desktop" | "new-window" | "settings"))
        )
    });
    s.set(Scope::Commands, "", &items, Ru);
    pinned('О', "new-window").paint(&mut b, T3);
    save("05-ribbon-shortcuts", &s.compose(b, T3, Ru));
    let mut b = blank();
    ribbon::ribbon(b.area, T3, Ru, RibbonMode::Expanded, false, 'О')
        .unwrap()
        .paint(&mut b, T3);
    b.merge(&dock_view().surface.cells);
    save("06-dock-dot-bell", &b);
}
