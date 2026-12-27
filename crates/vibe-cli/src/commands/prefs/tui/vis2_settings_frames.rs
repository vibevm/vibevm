#![deny(unsafe_code)]
use super::{
    state::PrefsApp,
    vis1a_settings_frames::{ansi, key},
};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Tier};
use ratatui_core::buffer::Buffer;
use ratatui_crossterm::crossterm::event::KeyCode as K;

pub(crate) fn prepare(s: &mut PrefsApp, idx: usize) {
    match idx {
        2 => {
            // The start-page target has an explicit language, not system default.
            let lang = s.lang.tr("en", "ru");
            let l1 = toml::from_str(&format!("vibe.ui.language='{lang}'")).unwrap();
            s.prefs = vibe_settings::resolver::resolve(
                vibe_settings::loader::LayeredRaw {
                    l1,
                    ..Default::default()
                },
                &s.schema,
                Default::default(),
                Default::default(),
            );
            s.select_first();
            s.form.as_mut().unwrap().reset(&s.prefs);
            assert_eq!(
                s.open_page.as_deref(),
                Some("vibe.prefs.appearance.language")
            );
        }
        3 => {
            assert!(s.select_search_target("vibe.prefs.agents.terminal", None));
            let mut settings = s.agents.draft.clone();
            settings.shell = "/bin/zsh".into();
            settings.scrollback = 5000;
            s.agents.sync(&settings);
            key(s, K::Down);
            key(s, K::Down);
            key(s, K::Right);
        }
        4 | 5 => {
            assert!(s.select_search_target("vibe.prefs.appearance.language", None));
            if idx == 4 {
                key(s, K::F(6));
                key(s, K::Char('x'));
            } else {
                key(s, K::Right);
                key(s, K::F(3));
            }
            assert!(s.danger_open());
        }
        6 | 7 => {
            assert!(s.select_search_target("vibe.prefs.vibemux", None));
            assert!(s.form.is_none());
            key(s, K::Right);
            if idx == 7 {
                key(s, K::Delete);
                assert!(s.danger_open());
            }
        }
        _ => {}
    }
}
pub(crate) fn export(b: &Buffer, l: UiLang, t: Tier, i: usize) -> anyhow::Result<()> {
    let names = [
        "01-confirm-reset-all-shortcuts",
        "02-settings-start-page",
        "03-settings-narrow",
        "04-confirm-clear-layer",
        "05-confirm-reset-changes",
        "06-settings-vibemux",
        "07-vibemux-del-confirm",
    ];
    let Some(dir) = std::env::var_os("VIS2_FRAMES_DIR") else {
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!(
            "{}-{}-{t:?}-{}x{}.ansi",
            names[i - 1],
            l.tr("en", "ru"),
            b.area.width,
            b.area.height
        )),
        ansi(b),
    )?;
    Ok(())
}
#[test]
fn safe_cancel_and_confirm() {
    let mut s = super::vis1a_settings_frames::fixture(2, UiLang::Ru, Tier::T3);
    key(&mut s, K::Down);
    key(&mut s, K::Down);
    key(&mut s, K::Right);
    assert!(s.has_unsaved_changes());
    for k in [K::F(3), K::Enter] {
        key(&mut s, k)
    }
    assert!(s.has_unsaved_changes());
    for k in [K::Char('r'), K::Tab, K::Enter] {
        key(&mut s, k)
    }
    assert!(!s.has_unsaved_changes());
}

#[test]
fn clear_is_modal_and_mux_writes_only_user_preferences() -> anyhow::Result<()> {
    use vibe_settings::{
        loader::{load_all, load_layer},
        resolver::resolve,
    };
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("settings.toml");
    let shared = dir.path().join("shared.toml");
    let local = dir.path().join("local.toml");
    std::fs::write(&path, "vibe.ui.language='ru'\nother=42\n")?;
    let schema = crate::commands::tree::tui::settings::build_schema();
    let prefs = resolve(
        load_all(&path, &shared, &local)?,
        &schema,
        Default::default(),
        Default::default(),
    );
    let mut s = PrefsApp::new(prefs, schema, super::state::PrefsCtx::new(false));
    s.bind_paths(path.clone(), shared, local);
    s.sync_mux();
    prepare(&mut s, 4);
    assert!(!s.mouse_focus(0));
    key(&mut s, K::Enter);
    assert!(load_layer(&path)?.contains_key("vibe"));
    for k in [K::Char('x'), K::Tab, K::Enter] {
        key(&mut s, k);
    }
    assert!(
        load_layer(&path)?
            .get("vibe")
            .and_then(|v| v.get("ui"))
            .and_then(|v| v.get("language"))
            .is_none()
    );
    prepare(&mut s, 6);
    key(&mut s, K::F(2));
    assert_eq!(s.vibemux.dirty(), 0);
    let saved = load_layer(&path)?;
    assert_eq!(saved["other"].as_integer(), Some(42));
    assert_eq!(saved["vibemux"]["leader"].as_str(), Some("f12"));
    Ok(())
}

#[test]
fn system_language_replaces_only_the_user_override() -> anyhow::Result<()> {
    use vibe_settings::{
        loader::{load_all, load_layer},
        resolver::resolve,
    };
    let dir = tempfile::tempdir()?;
    let user = dir.path().join("user.toml");
    let shared = dir.path().join("shared.toml");
    let local = dir.path().join("local.toml");
    std::fs::write(&user, "vibe.ui.language=\"ru\"\nother=42\n")?;
    let schema = crate::commands::tree::tui::settings::build_schema();
    let prefs = resolve(
        load_all(&user, &shared, &local)?,
        &schema,
        Default::default(),
        Default::default(),
    );
    let mut s = PrefsApp::new(prefs, schema, super::state::PrefsCtx::new(false));
    s.bind_paths(user.clone(), shared, local);
    s.select_first();
    key(&mut s, K::Tab);
    let codes = crate::commands::lang::language_codes();
    let ru = codes.iter().position(|&code| code == "ru").unwrap();
    let system = codes.iter().position(|&code| code == "system").unwrap();
    for _ in 0..(ru + codes.len() - system) % codes.len() {
        key(&mut s, K::Left);
    }
    assert!(s.has_unsaved_changes());
    key(&mut s, K::F(2));
    let saved = load_layer(&user)?;
    assert_eq!(saved["other"].as_integer(), Some(42));
    assert_eq!(saved["vibe"]["ui"]["language"].as_str(), Some("system"));
    assert!(!s.has_unsaved_changes());
    assert_eq!(
        s.form.unwrap().fields[0].control.current_value().as_str(),
        Some("system")
    );
    Ok(())
}
