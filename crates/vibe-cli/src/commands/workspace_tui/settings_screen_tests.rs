#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    settings::parse_palette,
    theme::{Role, Tier},
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn fixture() -> Result<(tempfile::TempDir, WorkspaceApp)> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let dot = root.join(".vibe");
    std::fs::create_dir(&dot)?;
    std::fs::write(
        dot.join("settings.local.toml"),
        "[vibe.tree]\ntier = 3\npalette = 'rose-pine'\n[vibe.ui]\nlanguage = 'en'\n",
    )?;
    let mut app = WorkspaceApp::new(Screen::Settings, None, root.into(), None, true);
    settings_screen::activate(&mut app)?;
    app.settings.as_mut().unwrap().bind_paths(
        root.join("user/settings.toml"),
        dot.join("settings.toml"),
        dot.join("settings.local.toml"),
    );
    Ok((tmp, app))
}

#[test]
fn palette_selection_repaints_panel_cells_and_shows_all_swatches() -> Result<()> {
    let (_tmp, mut app) = fixture()?;
    app.settings
        .as_mut()
        .unwrap()
        .open_page_focused("vibe.prefs.appearance.palette", "vibe.tree.palette");
    let area = Rect::new(0, 0, 100, 26);
    let mut buf = Buffer::empty(area);
    for (steps, name) in [
        (0, "rose-pine"),
        (4, "catppuccin-latte"),
        (1, "misanthropic-light"),
        (2, "midnight"),
    ] {
        app.active = Screen::Settings;
        for _ in 0..steps {
            let _ = shell::handle(&key(KeyCode::Right), &mut app)?;
        }
        if steps == 0 {
            let _ = shell::handle(&key(KeyCode::Up), &mut app)?;
        }
        let expected = Theme::new(parse_palette(Some(name)), Tier::T3);
        assert_eq!(app.theme.palette_name(), name);
        for screen in [Screen::Settings, Screen::Repos, Screen::Network] {
            app.active = screen;
            shell::draw(area, &mut buf, &mut app);
            for x in [9, 79] {
                assert_eq!(
                    buf[(x, 17)].bg,
                    expected.color(Role::Base),
                    "{screen:?} {name} x={x}"
                );
            }
            if screen == Screen::Settings {
                assert_eq!(buf[(99, 25)].bg, expected.color(Role::Base));
                let lines: Vec<String> = (0..area.height)
                    .map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect())
                    .collect();
                let options: Vec<_> = lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| l.contains("████████"))
                    .collect();
                assert_eq!(options.len(), 8, "{lines:#?}");
                for (y, l) in options {
                    let sample_name = l
                        .split_whitespace()
                        .find(|s| {
                            s.starts_with("rose-pine")
                                || s.starts_with("catppuccin-")
                                || s.starts_with("misanthropic-")
                                || *s == "midnight"
                        })
                        .unwrap();
                    let sample = Theme::new(parse_palette(Some(sample_name)), Tier::T3);
                    let x = l.chars().position(|c| c == '█').unwrap() as u16;
                    for (n, role) in [Role::Base, Role::Surface0, Role::Foam, Role::Text]
                        .into_iter()
                        .enumerate()
                    {
                        assert_eq!(buf[(x + 2 * n as u16, y as u16)].fg, sample.color(role));
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn inventory_enter_opens_manager_only_when_focused_and_unobstructed() -> Result<()> {
    let (_tmp, mut app) = fixture()?;
    for (id, screen) in [
        ("accounts", Screen::Network),
        ("repositories", Screen::Repos),
        ("packages", Screen::Repos),
    ] {
        app.active = Screen::Settings;
        let settings = app.settings.as_mut().unwrap();
        let page = format!("vibe.prefs.spot.{id}");
        settings
            .table
            .select(settings.rows.iter().position(|r| r.id == page));
        settings.preview_leaf();
        let _ = shell::handle(&key(KeyCode::Enter), &mut app)?;
        assert_eq!(app.active, Screen::Settings);
        let _ = shell::handle(&key(KeyCode::F(5)), &mut app)?;
        let _ = shell::handle(&key(KeyCode::Enter), &mut app)?;
        assert_eq!(app.active, Screen::Settings);
        let _ = shell::handle(&key(KeyCode::Enter), &mut app)?;
        assert_eq!(app.active, screen);
    }
    Ok(())
}
