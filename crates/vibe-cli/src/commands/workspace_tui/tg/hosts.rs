#![deny(unsafe_code)]
use super::UiLang;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::text::Line;
use ratatui_crossterm::crossterm::event::KeyCode;
use std::{
    io::Write,
    sync::mpsc::{self, Receiver},
};
use vibe_agents::{
    remote::{hosts::Attempt, ssh_keys::Key},
    state_api::w9_w10::Hosts,
};

type Probe = Receiver<(Attempt, Result<Key, &'static str>)>;
#[derive(Default)]
pub(super) struct View {
    store: Option<Hosts>,
    caption: Option<String>,
    editing: Option<String>,
    selected: usize,
    edit: Option<String>,
    probe: Option<Probe>,
    trust_focused: bool,
    prompt: Option<(String, String)>,
    error: bool,
}
fn discover(
    store: &mut Hosts,
    path: &std::path::Path,
    state: &std::path::Path,
) -> anyhow::Result<Option<String>> {
    super::super::agents_stage::settings::Settings::migrate(path, state)?;
    store.reload().map_err(anyhow::Error::msg)?;
    let mut layers = crate::commands::prefs::load(&std::env::current_dir()?)?.raw;
    layers.l1 = vibe_settings::loader::load_layer(path)?;
    // The host-only key used to live in remote. Migrate in memory for older registers.
    let canonical = layers
        .l1
        .get("agents")
        .and_then(|a| a.get("hosts"))
        .and_then(|h| h.get("machine_name"))
        .and_then(toml::Value::as_str);
    let config =
        vibe_settings::agents::AgentSettings::resolve(&layers).map_err(anyhow::Error::msg)?;
    let name = |section: &str| config.values.get(section)?.get("machine_name")?.as_str();
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok());
    Ok([
        name("hosts"),
        canonical,
        name("remote"),
        host.as_deref(),
        Some("localhost"),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|s| !s.is_empty() && !s.contains(char::is_control))
    .map(|s| s.chars().take(255).collect()))
}
#[test]
// effect-witness: SET-REMOTE-MACHINE-NAME
fn local_caption() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut view = View {
        store: Some(Hosts::open(tmp.path())?),
        ..Default::default()
    };
    let path = tmp.path().join("settings.toml");
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    for (section, name) in [("remote", "desk"), ("hosts", "lab")] {
        std::fs::write(&path, format!("agents.{section}.machine_name=' {name} '"))?;
        view.caption = discover(view.store.as_mut().unwrap(), &path, tmp.path())?;
        assert!(
            view.lines(UiLang::En, &theme, 100, 20)
                .iter()
                .any(|l| l.to_string() == format!("This computer: {name} · Rename"))
        );
    }
    Ok(())
}
#[test]
fn saved_hosts_are_discovered() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut store = Hosts::open(tmp.path())?;
    let path = tmp.path().join("settings.toml");
    assert_eq!(store.names().count(), 0);
    std::fs::write(
        &path,
        "[agents_native]\nssh_hosts=['example.test:22','other.test:2222']\n",
    )?;
    assert!(discover(&mut store, &path, tmp.path())?.is_some());
    assert_eq!(
        store.names().collect::<Vec<_>>(),
        ["example.test", "other.test:2222"]
    );
    assert!(store.begin("other.test:2222").is_ok());
    assert!(!std::fs::read_to_string(path)?.contains("ssh_hosts"));
    Ok(())
}
impl View {
    fn discover(&mut self) {
        if let Some(store) = &mut self.store
            && let Some(root) = vibe_core::settings::settings_dir()
        {
            let Ok(state) = crate::commands::agents::state_dir() else {
                self.error = true;
                return;
            };
            match discover(store, &root.join("settings.toml"), &state) {
                Ok(caption) => self.caption = caption,
                Err(_) => self.error = true,
            }
        }
    }
    pub fn refresh(&mut self) {
        if self.captures() {
            return;
        }
        if let Some(store) = &mut self.store {
            self.error = store.reload().is_err();
            self.discover();
            return;
        }
        let dir = crate::commands::agents::state_dir().ok();
        self.store = dir.and_then(|d| Hosts::open(&d).ok());
        self.error = self.store.is_none();
        self.discover();
    }
    pub fn captures(&self) -> bool {
        self.edit.is_some() || self.prompt.is_some() || self.probe.is_some()
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.probe else { return false };
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return false;
        }
        self.probe = None;
        if let (Ok((a, k)), Some(store)) = (result, &mut self.store) {
            let host = a.host().to_string();
            match store.finish(a, k) {
                Ok(fp) => {
                    self.trust_focused = false;
                    self.prompt = fp.map(|v| (host, v));
                    self.error = false
                }
                Err(_) => self.error = true,
            }
        } else {
            self.error = true
        }
        true
    }
    pub fn handle(&mut self, key: KeyCode) -> bool {
        if self.store.is_none() {
            self.refresh()
        }
        let Some(store) = &mut self.store else {
            return false;
        };
        if self.probe.is_some() {
            return true;
        }
        if let Some((host, fp)) = &self.prompt {
            let key = match key {
                KeyCode::Tab | KeyCode::BackTab => {
                    self.trust_focused = !self.trust_focused;
                    return true;
                }
                KeyCode::Enter if self.trust_focused => KeyCode::Char('1'),
                other => other,
            };
            match key {
                KeyCode::Char('1') => {
                    self.error = store.trust(host, fp).is_err();
                    if !self.error {
                        self.prompt = None;
                    }
                }
                KeyCode::Char('c' | 'C' | 'с' | 'С') => self.error = !copy(fp),
                KeyCode::Enter | KeyCode::Char('3') | KeyCode::Esc => {
                    store.cancel();
                    self.prompt = None;
                    self.error = false
                }
                _ => {}
            }
            return true;
        }
        if let Some(input) = &mut self.edit {
            match key {
                KeyCode::Esc => {
                    self.edit = None;
                    self.error = false
                }
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Char(c)
                    if input.len() < 520
                        && (c.is_ascii_alphanumeric() || ".-_:@/[]".contains(c)) =>
                {
                    input.push(c)
                }
                KeyCode::Enter => {
                    self.error = match &self.editing {
                        Some(old) => store.rename(old, input),
                        None => store.edit("add", input),
                    }
                    .is_err();
                    if !self.error {
                        let name = Hosts::normalize(input).unwrap_or_default();
                        self.selected = store.names().position(|v| v == name).unwrap_or_default();
                        self.edit = None;
                    }
                }
                _ => {}
            }
            return true;
        }
        let count = store.names().count();
        self.selected = self.selected.min(count.saturating_sub(1));
        let host = store.names().nth(self.selected).map(str::to_owned);
        match key {
            KeyCode::Char('+') => {
                self.editing = None;
                self.edit = Some(String::new());
                self.error = false
            }
            KeyCode::Char('e' | 'E' | 'р' | 'Р') => {
                self.editing = host.clone();
                self.edit = host;
                self.error = false;
            }
            KeyCode::Left => self.selected = self.selected.saturating_sub(1),
            KeyCode::Right => self.selected = (self.selected + 1).min(count.saturating_sub(1)),
            KeyCode::Char('d' | 'D' | 'д' | 'Д') | KeyCode::Enter => {
                let i = store
                    .names()
                    .position(|n| n == store.default_host())
                    .map_or(0, |i| i + 1);
                let next = store.names().nth(i).unwrap_or("here").to_owned();
                self.error = store.edit("default_set", &next).is_err()
            }
            KeyCode::Char('p' | 'P' | 'п' | 'П') => {
                if let Some(h) = host {
                    match store.begin(&h) {
                        Ok(a) => {
                            let (tx, rx) = mpsc::channel();
                            self.probe = Some(rx);
                            self.error = false;
                            std::thread::spawn(move || {
                                let _ = tx.send((a, Hosts::scan(&h)));
                            });
                        }
                        Err(_) => self.error = true,
                    }
                }
            }
            KeyCode::Char('f' | 'F' | 'з' | 'З') => {
                if let Some(h) = host {
                    self.error = store.forget(&h).is_err()
                }
            }
            _ => return false,
        }
        true
    }
    pub fn lines(&self, l: UiLang, theme: &Theme, width: u16, height: u16) -> Vec<Line<'static>> {
        let ru = matches!(l, UiLang::Ru);
        let mut lines = vec![];
        if let Some(s) = &self.store {
            let default = match s.default_host() {
                "here" => l.tr("here", "здесь"),
                other => other,
            };
            lines.push(Line::styled(
                format!(
                    "{} {default} ▾",
                    l.tr("D Launch new agents on", "Д Запускать новых агентов")
                ),
                theme.key(),
            ));
            lines.push(Line::styled(
                l.tr("+ Add host… · E Edit", "+ Добавить хост… · Р Изменить"),
                theme.key(),
            ));
            lines.push(Line::styled(
                l.tr("P Test connection", "П Проверить связь"),
                theme.key(),
            ));
            lines.push(Line::styled(
                l.tr("F Forget host key", "З Забыть ключ хоста"),
                theme.key(),
            ));
            if let Some(host) = s.names().nth(self.selected) {
                lines.push(Line::styled(
                    format!("< {host} >  {}", s.catalog.health(host).word(ru)),
                    theme.text(),
                ));
                if let Some((text, _)) = s.catalog.unreachable(host, ru) {
                    lines.push(Line::styled(text, theme.warning()))
                }
            }
        }
        if self.error {
            lines.push(Line::styled(
                l.tr("Host operation failed", "Ошибка операции с хостом"),
                theme.warning(),
            ));
        }
        if let Some(input) = &self.edit {
            lines.push(Line::styled(
                format!("{}: {input}_", l.tr("Hostname", "Имя хоста")),
                theme.text(),
            ));
        }
        if let Some(address) = &self.caption {
            lines.push(Line::from(format!(
                "{}: {address} · {}",
                l.tr("This computer", "Этот компьютер"),
                l.tr("Rename", "Переименовать")
            )));
        }
        if let Some((host, fp)) = &self.prompt {
            let mut strip = vec![Line::styled(
                format!("{} {host} · ED25519", l.tr("New host", "Новый хост")),
                theme.warning(),
            )];
            for chunk in fp.as_bytes().chunks(width.max(1) as usize) {
                strip.push(Line::styled(
                    String::from_utf8_lossy(chunk).into_owned(),
                    theme.text(),
                ));
            }
            strip.push(Line::styled(
                if self.trust_focused {
                    l.tr(
                        "[1 Trust] · 3 Cancel · C Copy",
                        "[1 Доверять] · 3 Отмена · С Копировать",
                    )
                } else {
                    l.tr(
                        "1 Trust · [3 Cancel] · C Copy",
                        "1 Доверять · [3 Отмена] · С Копировать",
                    )
                },
                theme.key(),
            ));
            strip.push(Line::styled(
                if self.trust_focused {
                    l.tr(
                        "Enter — Trust · Tab — switch · Esc — cancel",
                        "Enter — Доверять · Tab — к кнопке · Esc — отмена",
                    )
                } else {
                    l.tr(
                        "Enter — cancel · Tab — switch · Esc — cancel",
                        "Enter — отмена · Tab — к кнопке · Esc — отмена",
                    )
                },
                theme.dim(),
            ));
            lines.resize(
                (height as usize).saturating_sub(strip.len()),
                Line::default(),
            );
            lines.extend(strip);
        }
        lines
    }
}
fn copy(fp: &str) -> bool {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("clip.exe", &[])
    } else if cfg!(target_os = "macos") {
        ("pbcopy", &[])
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        ("wl-copy", &[])
    } else {
        ("xclip", &["-selection", "clipboard"])
    };
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut w| w.write_all(fp.as_bytes()).is_ok());
    child.wait().is_ok_and(|s| s.success()) && sent
}

#[cfg(test)]
mod tests {
    use super::super::{Row, TgState, TransportKind};
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
    #[test]
    fn edit_nonstandard_endpoint_and_trust_only_that_port() {
        let dir = tempfile::tempdir().unwrap();
        let mut view = View {
            store: Some(Hosts::open(dir.path()).unwrap()),
            ..Default::default()
        };
        for c in "+ssh://user@other.test:2222".chars() {
            view.handle(KeyCode::Char(c));
        }
        view.handle(KeyCode::Enter);
        view.handle(KeyCode::Char('e'));
        view.handle(KeyCode::Backspace);
        view.handle(KeyCode::Char('3'));
        view.handle(KeyCode::Enter);
        let store = view.store.as_mut().unwrap();
        let name = "user@other.test:2223";
        assert_eq!(store.names().next(), Some(name));
        let attempt = store.begin(name).unwrap();
        let key = Key::parse(
            "ssh-ed25519",
            "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f",
        )
        .unwrap();
        let fp = store.finish(attempt, Ok(key)).unwrap().unwrap();
        store.trust(name, &fp).unwrap();
        let path = dir.path().join("known_hosts");
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("[other.test]:2223 ssh-ed25519 ")
        );
        store.forget(name).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "");
    }
    #[test]
    fn add_default_probe_cancel_trust_and_forget() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = TgState::default();
        state.hosts.store = Some(Hosts::open(dir.path()).unwrap());
        let hit = |s: &mut TgState, k| {
            s.handle(KeyEvent::new(k, KeyModifiers::NONE), UiLang::En);
        };
        hit(&mut state, KeyCode::End);
        assert_eq!(
            state.selected_node(),
            Some(Row::Provider(TransportKind::Hosts))
        );
        for c in "+example.invalid".chars() {
            hit(&mut state, KeyCode::Char(c))
        }
        hit(&mut state, KeyCode::Enter);
        hit(&mut state, KeyCode::Char('Д'));
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let lines = |v: &View, l| {
            v.lines(l, &t, 100, 20)
                .into_iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let ru = lines(&state.hosts, UiLang::Ru);
        assert!(ru.contains("отключён"));
        assert!(lines(&state.hosts, UiLang::En).contains("disconnected"));
        assert!(
            ru.contains("Д Запускать") && ru.contains("З Забыть"),
            "{ru}"
        );
        assert_eq!(
            Hosts::open(dir.path()).unwrap().default_host(),
            "example.invalid"
        );
        let path = dir.path().join("known_hosts");
        for action in [
            KeyCode::Enter,
            KeyCode::Esc,
            KeyCode::Char('3'),
            KeyCode::Char('1'),
        ] {
            let store = state.hosts.store.as_mut().unwrap();
            let a = store.begin("example.invalid").unwrap();
            assert!(lines(&state.hosts, UiLang::En).contains("connecting"));
            assert!(lines(&state.hosts, UiLang::Ru).contains("подключается"));
            let key = Key::parse(
                "ssh-ed25519",
                "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f",
            )
            .unwrap();
            let (tx, rx) = mpsc::channel();
            state.hosts.probe = Some(rx);
            tx.send((a, Ok(key))).unwrap();
            assert!(state.poll());
            assert!(state.hosts.prompt.is_some());
            assert!(state.captures_keys());
            assert!(!path.exists());
            assert!(
                lines(&state.hosts, UiLang::Ru)
                    .contains("Enter — отмена · Tab — к кнопке · Esc — отмена")
            );
            assert!(
                lines(&state.hosts, UiLang::En)
                    .contains("Enter — cancel · Tab — switch · Esc — cancel")
            );
            if matches!(action, KeyCode::Char('1') | KeyCode::Esc) {
                hit(&mut state, KeyCode::Tab);
                assert!(lines(&state.hosts, UiLang::Ru).contains("Enter — Доверять"));
            }
            hit(
                &mut state,
                if action == KeyCode::Char('1') {
                    KeyCode::Enter
                } else {
                    action
                },
            );
            assert!(!state.captures_keys());
        }
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .starts_with("example.invalid ssh-ed25519 ")
        );
        hit(&mut state, KeyCode::Char('з'));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "");
    }
}

#[cfg(test)]
mod prefs_effects_tests;
