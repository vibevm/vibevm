use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use vibe_mux::protocol::{PaneId, SessionId, Size};
use vibe_tui_kit::{
    UiLang, UiTier,
    collision::Terminal,
    widgets::{RibbonMode, RibbonTarget},
};
use vibemux::{
    compositor::encode_frame,
    input::{KeyCode, LeaderKey},
    services::sessions::{Exit, Sessions},
    shell::workflows::{sessions::*, settings::*},
};

fn settings(tier: UiTier) -> Settings {
    Settings::new(
        Preview {
            ribbon: RibbonMode::AutoHide,
            dock: DockMode::Always,
            leader: LeaderKey::CtrlB,
            reduce_motion: false,
            tier,
        },
        Terminal::default(),
    )
}

fn frame(name: &str, l: UiLang, tier: UiTier, draw: impl FnOnce(Rect, &mut Buffer)) -> String {
    let a = Rect::new(0, 0, 120, 36);
    let mut b = Buffer::empty(a);
    draw(a, &mut b);
    let ansi = encode_frame(None, &b, tier);
    if tier == UiTier::T0 {
        for c in &b.content {
            for color in [c.fg, c.bg, c.underline_color] {
                assert!(!matches!(color, ratatui_core::style::Color::Rgb(..)));
            }
        }
        let output = String::from_utf8_lossy(&ansi);
        assert!(!output.contains("38;2;") && !output.contains("48;2;"));
    } else if l == UiLang::Ru
        && let Some(path) = std::env::var_os("VIBEMUX_EARLY_FRAMES_DIR")
    {
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(
            std::path::PathBuf::from(path).join(format!("{name}.ansi")),
            ansi,
        )
        .unwrap();
    }
    b.content.iter().map(|c| c.symbol()).collect()
}

#[test]
fn dual_settings() {
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let mut s = settings(tier);
            assert!(!s.receipt(LeaderKey::CtrlB.key()));
            assert!(s.receipt(LeaderKey::F12.key()));
            assert!(s.audit(&[]).errors.is_empty());
            assert!(!s.audit(&[&[LeaderKey::F12.key()]]).errors.is_empty());
            let page = frame("09-settings-page", l, tier, |a, b| {
                s.page(l, "L1", &[], a, b)
            });
            for text in [
                l.tr("0 Settings", "0 Настройки"),
                "s7",
                l.tr("F12 received", "F12 получена"),
                "L1",
            ] {
                assert!(page.contains(text));
            }
            let ribbon = frame("10-ribbon-settings", l, tier, |a, b| {
                assert_eq!(s.ribbon(l, a, b).len(), 7)
            });
            assert!(ribbon.contains(l.tr("All settings…", "Все настройки…")));
            assert_eq!(
                s.command(RibbonTarget::Command(5)),
                Some(SettingsIntent::OpenPage)
            );
            s.selected = Setting::Dock;
            for (mode, title) in [
                (DockMode::Always, l.tr("Always", "Всегда")),
                (DockMode::Hide, l.tr("Hide", "Скрывать")),
                (DockMode::Off, l.tr("Off", "Выкл.")),
            ] {
                assert_eq!(s.draft.dock, mode);
                let a = Rect::new(0, 0, 120, 36);
                let mut b = Buffer::empty(a);
                s.ribbon(l, a, &mut b);
                let labels: String = b.content.iter().map(|c| c.symbol()).collect();
                assert!(labels.contains(&format!("Dock: {title}")));
                assert!(matches!(
                    s.command(RibbonTarget::Command(1)),
                    Some(SettingsIntent::Preview(Setting::Dock, _))
                ));
            }
            s.selected = Setting::Grids;
            let a = Rect::new(0, 0, 120, 36);
            let mut b = Buffer::empty(a);
            s.page(l, "L1", &[], a, &mut b);
            assert!(
                b.content
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .contains("vibemux.grids")
            );
            assert_eq!(s.activate(s.selected), SettingsIntent::OpenGridEditor);
        }
    }
}

#[test]
fn running_only_and_return() {
    let id = SessionId(7);
    let size = Size {
        cols: 120,
        rows: 36,
    };
    let small = Size { cols: 80, rows: 24 };
    let mut h = Sessions::default();
    h.detach(id, size);
    h.exited(
        id,
        Exit {
            pane: PaneId(3),
            code: Some(42),
        },
    );
    let history = h.attach(id, small).unwrap();
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T3, UiTier::T0] {
            let activity = l.tr("Build finished", "Сборка завершена");
            let rows = [Running {
                id,
                name: "dev",
                clients: &["laptop", "ssh"],
                activity,
                desktops: &[Desktop {
                    name: "src",
                    size,
                    windows: &[Rect::new(0, 0, 60, 36), Rect::new(60, 0, 60, 36)],
                }],
            }];
            let mut picker = SessionPicker::default();
            let page = frame("11-sessions", l, tier, |a, b| {
                picker.render(&rows, l, tier, a, b)
            });
            for text in [
                "src",
                "laptop, ssh",
                activity,
                l.tr("New session", "Новая сессия"),
            ] {
                assert!(page.contains(text));
            }
            assert!(!page.contains("Можно восстановить") && !page.contains("Restorable"));
            assert_eq!(
                picker.key(KeyCode::Char('V'), &rows),
                Some(SessionIntent::Attach {
                    id,
                    view_only: true
                })
            );
            picker.key(KeyCode::Down, &rows);
            assert_eq!(picker.key(KeyCode::Enter, &rows), Some(SessionIntent::New));
            let card = frame("12-welcome-back", l, tier, |a, b| {
                ReturnCard {
                    history: &history,
                    size: small,
                    activity,
                    lang: l,
                    tier,
                }
                .render(a, b)
            });
            for text in [
                activity,
                "42",
                "80×24",
                l.tr("Welcome back", "С возвращением"),
                l.tr("larger screen", "большом экране"),
            ] {
                assert!(card.contains(text));
            }
            let summary = detached(l, "dev\n", "vibemux attach dev");
            assert_eq!(summary.lines().count(), 1);
            let outer = frame("13-detached", l, tier, |a, b| {
                Line::from(summary).render(a, b)
            });
            assert!(
                outer.contains(l.tr("Detached", "Отключено"))
                    && outer.contains("vibemux attach dev")
            );
        }
    }
}
