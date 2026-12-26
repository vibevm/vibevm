#![deny(unsafe_code)]
use super::super::state::PrefsApp;
use std::{fs, io::ErrorKind, path::PathBuf};
use vibe_settings::{
    agents::{Writer, save_setting},
    loader::Layer,
};

impl PrefsApp {
    fn history_dir(&self) -> anyhow::Result<PathBuf> {
        #[cfg(test)]
        return self
            .agents
            .test_state
            .clone()
            .ok_or_else(|| anyhow::anyhow!("missing test state"));
        #[cfg(not(test))]
        crate::commands::agents::state_dir()
    }

    pub(in super::super) fn history_size(&self) -> String {
        let Ok(dir) = self.history_dir() else {
            return "—".into();
        };
        match fs::metadata(dir.join("history.sqlite")) {
            Ok(m) => match m.len() {
                n if n >= 1_048_576 => format!("{:.1} MiB", n as f64 / 1_048_576.),
                n if n >= 1024 => format!("{:.1} KiB", n as f64 / 1024.),
                n => format!("{n} B"),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => "0 B".into(),
            Err(_) => "—".into(),
        }
    }

    fn remove_history_index(&self) -> anyhow::Result<()> {
        let dir = self.history_dir()?;
        for suffix in ["", "-wal", "-shm", "-journal"] {
            if let Err(e) = fs::remove_file(dir.join(format!("history.sqlite{suffix}")))
                && e.kind() != ErrorKind::NotFound
            {
                return Err(e.into());
            }
        }
        Ok(())
    }

    pub(in super::super) fn update_history(&mut self, enabled: bool, delete: bool) {
        let l = self.lang;
        // Never skip the write on deletion, even when the displayed switch is off.
        if save_setting(
            self.paths.path(Layer::L1),
            Layer::L1,
            Writer::InteractiveTui,
            "agents.session_history.search_enabled",
            enabled.into(),
        )
        .is_err()
        {
            self.flash = Some(
                l.tr(
                    "Cannot save search setting; index unchanged",
                    "Не удалось сохранить настройку поиска; индекс не изменён",
                )
                .into(),
            );
            return;
        }
        self.agents.search_history = enabled;
        if delete {
            self.flash = Some(
                if self.remove_history_index().is_ok() {
                    l.tr("Index deleted", "Индекс удалён")
                } else {
                    l.tr(
                        "Search disabled; cannot delete index",
                        "Поиск отключён; не удалось удалить индекс",
                    )
                }
                .into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::vis1a_settings_frames::{fixture, key, text};
    use super::*;
    use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Tier};
    use ratatui_crossterm::crossterm::event::KeyCode as K;
    use std::path::Path;

    fn page(dir: &Path, lang: UiLang) -> PrefsApp {
        let mut app = fixture(14, lang, Tier::T3);
        app.bind_paths(
            dir.join("settings.toml"),
            dir.join("repo"),
            dir.join("local"),
        );
        app.agents.test_state = Some(dir.into());
        app.agents.controls_loaded = false;
        app.form_focused = true;
        app
    }
    fn enabled(dir: &Path) -> bool {
        vibe_settings::loader::load_layer(&dir.join("settings.toml")).unwrap()["agents"]["session_history"]["search_enabled"].as_bool().unwrap()
    }
    #[test]
    fn renders_and_persists_then_deletes() -> anyhow::Result<()> {
        for l in [UiLang::En, UiLang::Ru] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            let index = dir.join("history.sqlite");
            fs::File::create(&index)?.set_len(2048)?;
            let mut app = page(dir, l);
            let frame = text(&mut app, 120, 36);
            for label in [
                l.tr("Search session text", "Поиск по тексту сессий"),
                l.tr("Delete index", "Удалить индекс"),
                "2.0 KiB",
                l.tr("● no", "● нет"),
            ] {
                assert!(frame.contains(label), "{frame}");
            }
            for expected in [true, false, true] {
                key(&mut app, K::Enter);
                assert_eq!(enabled(dir), expected);
            }
            let mut reopened = page(dir, l);
            assert!(text(&mut reopened, 120, 36).contains(l.tr("● yes", "● да")));
            key(&mut reopened, K::Down);
            key(&mut reopened, K::Enter);
            assert!(!enabled(dir));
            assert!(!index.exists());
            assert_eq!(reopened.history_size(), "0 B");
        }
        Ok(())
    }
    #[test]
    fn failed_write_preserves_index() -> anyhow::Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let index = dir.join("history.sqlite");
        fs::write(&index, b"unchanged")?;
        let mut app = page(dir, UiLang::En);
        key(&mut app, K::Enter);
        assert!(enabled(dir));
        app.bind_paths(
            dir.join("settings.toml/invalid"),
            dir.join("repo"),
            dir.join("local"),
        );
        key(&mut app, K::Down);
        key(&mut app, K::Enter);
        assert!(app.flash.as_deref().unwrap().contains("Cannot save"));
        assert!(app.agents.search_history && enabled(dir));
        assert_eq!(fs::read(index)?, b"unchanged");
        Ok(())
    }
}
