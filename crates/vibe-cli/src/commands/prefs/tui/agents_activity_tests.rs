#![deny(unsafe_code)]
use super::{
    input,
    state::PrefsApp,
    vis1a_settings_frames::{fixture, key, text},
};
use crate::commands::{
    tg_i18n::UiLang::{self, En, Ru},
    tree::tui::theme::Tier,
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers};
use tempfile::TempDir;
use vibe_settings::loader::load_layer;

fn open(dir: &TempDir, page: usize, l: UiLang) -> PrefsApp {
    let mut a = fixture(page, l, Tier::T3);
    a.bind_paths(
        dir.path().join("user"),
        dir.path().join("repo"),
        dir.path().join("local"),
    );
    a
}
fn save(a: &mut PrefsApp) {
    let event = Event::Key(KeyEvent::new(K::Char('s'), KeyModifiers::CONTROL));
    let _ = input::handle(&event, a).unwrap();
    assert_eq!(a.agents.dirty, 0, "{:?}", a.flash);
}
#[test]
fn chat_round_trip_and_layer_override() -> anyhow::Result<()> {
    for l in [En, Ru] {
        let d = tempfile::tempdir()?;
        let repo = d.path().join("repo");
        std::fs::write(&repo, "[agents.chat]\nwidth='wide'\n")?;
        let mut a = open(&d, 12, l);
        let frame = text(&mut a, 130, 42);
        assert!(
            frame.contains(l.tr("Chat width", "Ширина Беседы"))
                && frame.contains(l.tr("wide", "широкая")),
            "{frame}"
        );
        for i in 0..11 {
            key(&mut a, if i % 2 == 0 { K::Enter } else { K::Char(' ') });
            key(&mut a, K::Down);
        }
        assert_eq!(a.agents.dirty, 11);
        save(&mut a);
        assert_eq!(
            load_layer(&repo)?["agents"]["chat"]["width"].as_str(),
            Some("wide")
        );
        assert_eq!(
            load_layer(&d.path().join("local"))?["agents"]["chat"]["width"].as_str(),
            Some("full")
        );
        let raw = load_layer(&d.path().join("user"))?;
        let chat = &raw["agents"]["chat"];
        assert_eq!(chat["idle_stop_minutes"].as_integer(), Some(60));
        assert_eq!(chat["default_surface"].as_str(), Some("chat"));
        assert_eq!(chat["send_shortcut"].as_str(), Some("mod-enter"));
        for name in [
            "turn_diff_summary",
            "queue_follow_ups",
            "auto_name",
            "resume_on_restart",
            "composer_markdown",
            "prompt_suggestions",
            "scroll_to_latest_on_send",
        ] {
            assert_eq!(chat[name].as_bool(), Some(false), "{name}");
        }
        let mut b = open(&d, 12, l);
        let frame = text(&mut b, 130, 42);
        assert!(
            frame.contains(l.tr("full", "полная"))
                && frame.contains(l.tr("mod-enter", "Ctrl/⌘+Enter")),
            "{frame}"
        );
        key(&mut b, K::Char('x'));
        assert_eq!(b.agents.dirty, 1);
        for code in [K::F(3), K::Tab, K::Enter] {
            key(&mut b, code);
        }
        assert_eq!(b.agents.dirty, 0);
        assert!(text(&mut b, 130, 42).contains(l.tr("full", "полная")));
    }
    Ok(())
}

#[test]
fn automation_round_trip_preserves_workspace_options() -> anyhow::Result<()> {
    for l in [En, Ru] {
        let d = tempfile::tempdir()?;
        let user = d.path().join("user");
        std::fs::write(
            &user,
            "[agents.automations.workspace_mode]\nbase_branch='stable'\n",
        )?;
        let mut a = open(&d, 7, l);
        let before = text(&mut a, 130, 42);
        assert!(
            before.contains(l.tr("Workspace mode", "Режим дерева"))
                && before.contains(l.tr("inherit", "наследовать")),
            "{before}"
        );
        for _ in 0..5 {
            key(&mut a, K::Char(' '));
            key(&mut a, K::Down);
        }
        assert_eq!(a.agents.dirty, 5);
        key(&mut a, K::F(2));
        assert_eq!(a.agents.dirty, 0, "{:?}", a.flash);
        let raw = load_layer(&user)?;
        let values = &raw["agents"]["automations"];
        assert_eq!(values["enabled"].as_bool(), Some(false));
        assert_eq!(values["reuse_session"].as_bool(), Some(true));
        assert_eq!(values["skip_delete_confirm"].as_bool(), Some(true));
        assert_eq!(values["workspace_mode"]["mode"].as_str(), Some("existing"));
        assert_eq!(
            values["workspace_mode"]["base_branch"].as_str(),
            Some("stable")
        );
        assert_eq!(values["setup_decision"].as_str(), Some("run"));
        let after = text(&mut open(&d, 7, l), 130, 42);
        assert!(
            after.contains(l.tr("existing", "существующее"))
                && after.contains(l.tr("run", "выполнить")),
            "{after}"
        );
    }
    Ok(())
}

#[test]
fn bot_round_trip_and_name_validation() -> anyhow::Result<()> {
    for l in [En, Ru] {
        let d = tempfile::tempdir()?;
        let mut a = open(&d, 13, l);
        let before = text(&mut a, 130, 42);
        assert!(
            before.contains(l.tr("Bot name", "Имя бота"))
                && before.contains(l.tr("every 4 hours", "каждые 4 часа")),
            "{before}"
        );
        for code in [K::Enter, K::Down, K::Char(' '), K::Enter] {
            key(&mut a, code);
        }
        assert!(a.agents.edit.is_some());
        for c in "  Маяк 2 ".chars() {
            key(&mut a, K::Char(c));
        }
        for code in [K::Enter, K::Down, K::Left] {
            key(&mut a, code);
        }
        assert_eq!(a.agents.dirty, 3);
        save(&mut a);
        let raw = load_layer(&d.path().join("user"))?;
        let values = &raw["agents"]["bots"];
        assert_eq!(values["enabled"].as_bool(), Some(false));
        assert_eq!(values["bot_name"].as_str(), Some("Маяк 2"));
        assert_eq!(
            values["bot_proactive_scan_cadence"].as_str(),
            Some("mornings")
        );
        let after = text(&mut open(&d, 13, l), 130, 42);
        assert!(
            after.contains("Маяк 2") && after.contains(l.tr("mornings", "по утрам")),
            "{after}"
        );
    }
    Ok(())
}

#[test]
fn edit_local_personal_automation() -> anyhow::Result<()> {
    let d = tempfile::tempdir()?;
    let local = d.path().join("local");
    std::fs::write(&local, "agents.automations.enabled=false")?;
    for expected in [true, false] {
        let mut a = open(&d, 7, En);
        key(&mut a, K::Enter);
        save(&mut a);
        assert_eq!(
            load_layer(&local)?["agents"]["automations"]["enabled"].as_bool(),
            Some(expected)
        );
        assert!(!d.path().join("user").exists());
    }
    Ok(())
}
