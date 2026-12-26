#![deny(unsafe_code)]
use super::super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

#[test]
fn resume_confirmation() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("vibevm");
    std::fs::create_dir_all(&root)?;
    let mut app = WorkspaceApp::new(Screen::Agents, None, root, None, true);
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::RosePine, Tier::T3);
    app.roster.inbox_active = true;
    app.roster.pult.stage.paused = Some("pressure".into());
    app.roster.pult.stage.paused_pending = 3;
    let key = |app: &mut WorkspaceApp, code| {
        shell::handle(&Event::Key(KeyEvent::new(code, M::NONE)), app).map(drop)
    };
    for (name, expected) in [
        (
            "01-paused-banner-ru-T3",
            "Автоматизации на паузе: высокая нагрузка · пропущено 3 запуска",
        ),
        (
            "02-resume-confirm-ru-T3",
            "Пропущенные на паузе запуски не выполнятся: 3",
        ),
    ] {
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        shell::draw(b.area, &mut b, &mut app);
        let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(text.contains(expected) && !text.contains("R · "), "{text}");
        if let Some(dir) = std::env::var_os("W10_C1_FRAMES_DIR").map(std::path::PathBuf::from) {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{name}.ansi")), ansi(&b))?;
        }
        if !app.roster.pult.stage.confirm_resume {
            assert!(text.contains("К — возобновить  Ф — подробнее"), "{text}");
            key(&mut app, K::Char('К'))?;
        }
        assert!(app.roster.pult.stage.confirm_resume);
        assert!(app.roster.pult.stage.requests.is_empty());
    }
    for cancel in [K::Esc, K::Char('n'), K::Char('т')] {
        key(&mut app, cancel)?;
        assert!(!app.roster.pult.stage.confirm_resume);
        assert!(app.roster.pult.stage.requests.is_empty());
        key(&mut app, K::Char('К'))?;
        assert!(app.roster.pult.stage.confirm_resume);
    }
    key(&mut app, K::Enter)?;
    assert!(matches!(
        app.roster.pult.stage.requests.pop_front(),
        Some(agents_stage::Request::ResumeAutomation)
    ));
    Ok(())
}
fn ansi(buf: &Buffer) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                for (prefix, color) in [(38, cell.fg), (48, cell.bg)] {
                    if let Some(hex) = color.to_string().strip_prefix("#") {
                        let [r, g, b] =
                            [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
                        write!(text, "\x1b[{prefix};2;{r};{g};{b}m").unwrap();
                    }
                }
                for (name, _) in cell.modifier.iter_names() {
                    let n = match name {
                        "BOLD" => 1,
                        "DIM" => 2,
                        "ITALIC" => 3,
                        "UNDERLINED" => 4,
                        "REVERSED" => 7,
                        _ => continue,
                    };
                    write!(text, "\x1b[{n}m").unwrap();
                }
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}
