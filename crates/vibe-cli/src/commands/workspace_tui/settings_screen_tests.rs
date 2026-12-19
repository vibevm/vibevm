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
fn external_diff_modal_opens_editor_and_saves_only_to_user() -> Result<()> {
    use crate::commands::tree::tui::settings::ui_prefs::DIFF_EXTERNAL_TOOL;
    use foreground::external_diff::ExternalDiffError;
    for lang in [UiLang::Ru, UiLang::En] {
        let (tmp, mut app) = fixture()?;
        let project = tmp.path().join(".vibe/settings.toml");
        let supplied = "[vibe.diff]\nexternal-tool = 'project-command'\n";
        std::fs::write(&project, supplied)?;
        app.settings = None;
        app.active = Screen::Files;
        app.lang = lang;
        app.external_error = Some(ExternalDiffError::NotConfigured.into());
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
        shell::draw(buf.area, &mut buf, &mut app);
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(
            text.contains(lang.tr("[ Open settings ]", "[ Открыть настройки ]")),
            "{text}"
        );
        assert!(text.contains(lang.tr("[ Close ]", "[ Закрыть ]")));
        assert!(!text.contains("settings.toml"));
        for code in [KeyCode::Right, KeyCode::Left, KeyCode::Enter] {
            let _ = shell::handle(&key(code), &mut app)?;
        }
        assert_eq!(app.active, Screen::Settings);
        assert!(app.external_error.is_none());
        let settings = app.settings.as_mut().unwrap();
        settings.lang = lang;
        assert_eq!(
            settings.open_page.as_deref(),
            Some("vibe.prefs.appearance.editor")
        );
        assert!(settings.form_focused);
        let field = settings.form.as_ref().unwrap().focused_field().unwrap();
        assert_eq!(field.key, DIFF_EXTERNAL_TOOL);
        assert_ne!(
            field.control.current_value().as_str(),
            Some("project-command")
        );
        shell::draw(buf.area, &mut buf, &mut app);
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(
            text.contains(lang.tr("External diff tool", "Программа сравнения")),
            "{text}"
        );
        assert!(text.contains("meld {left} {right}"));
    }
    let (tmp, mut app) = fixture()?;
    let local = tmp.path().join(".vibe/settings.local.toml");
    let before = std::fs::read(&local)?;
    settings_screen::open_external_diff_setting(&mut app)?;
    let command = "meld {left} {right}";
    let current = app
        .settings
        .as_ref()
        .unwrap()
        .form
        .as_ref()
        .unwrap()
        .focused_field()
        .unwrap()
        .control
        .current_value();
    for _ in current.as_str().unwrap().chars() {
        let _ = shell::handle(&key(KeyCode::Backspace), &mut app)?;
    }
    for c in command.chars() {
        let _ = shell::handle(&key(KeyCode::Char(c)), &mut app)?;
    }
    let save = Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let _ = shell::handle(&save, &mut app)?;
    let user = vibe_settings::loader::load_layer(&tmp.path().join("user/settings.toml"))?;
    assert_eq!(
        user["vibe"]["diff"]["external-tool"].as_str(),
        Some(command)
    );
    assert_eq!(std::fs::read(local)?, before);
    assert!(!tmp.path().join(".vibe/settings.toml").exists());
    Ok(())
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
