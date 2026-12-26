#![deny(unsafe_code)]
use super::{
    agents_pages_state::Value as Control,
    form::LayerPaths,
    settings_agents_pages::{Field, Row},
};
use crate::commands::tg_i18n::UiLang;
use toml::Value;
use vibe_settings::{
    agents::{AgentSettings, Writer, save_setting},
    loader::{Layer, LayeredRaw, load_layer},
};

use Kind::*;
enum Kind {
    Toggle,
    Pick(&'static [(&'static str, &'static str)]),
    Minutes,
    Workspace,
    Name,
}
const MINUTES: &[i64] = &[0, 15, 30, 60, 120, 240, 480, 1440];
const MODES: &[(&str, &str)] = &[
    ("new per run", "новое при запуске"),
    ("existing", "существующее"),
];
struct Spec {
    key: &'static str,
    en: &'static str,
    ru: &'static str,
    kind: Kind,
}
macro_rules! field {
    ($key:literal,$en:literal,$ru:literal,$kind:expr) => {
        Spec {
            key: concat!("agents.", $key),
            en: $en,
            ru: $ru,
            kind: $kind,
        }
    };
}
const FIELDS: &[Spec] = &[
    field!(
        "chat.width",
        "Chat width",
        "Ширина чата",
        Pick(&[
            ("comfortable", "обычная"),
            ("wide", "широкая"),
            ("full", "полная")
        ])
    ),
    field!(
        "chat.default_surface",
        "Default surface",
        "Основной интерфейс",
        Pick(&[("terminal", "терминал"), ("chat", "чат")])
    ),
    field!(
        "chat.turn_diff_summary",
        "Turn diff summary",
        "Итог изменений за ход",
        Toggle
    ),
    field!(
        "chat.queue_follow_ups",
        "Queue follow-ups",
        "Очередь сообщений",
        Toggle
    ),
    field!(
        "chat.auto_name",
        "Auto-name chats",
        "Автоматическое название",
        Toggle
    ),
    field!(
        "chat.resume_on_restart",
        "Resume on restart",
        "Восстанавливать после перезапуска",
        Toggle
    ),
    field!(
        "chat.composer_markdown",
        "Markdown in composer",
        "Разметка Markdown при вводе",
        Toggle
    ),
    field!(
        "chat.prompt_suggestions",
        "Prompt suggestions",
        "Подсказки запросов",
        Toggle
    ),
    field!(
        "chat.scroll_to_latest_on_send",
        "Scroll to latest on send",
        "Прокручивать при отправке",
        Toggle
    ),
    field!(
        "chat.idle_stop_minutes",
        "Idle stop (minutes)",
        "Минут до остановки",
        Minutes
    ),
    field!(
        "chat.send_shortcut",
        "Send shortcut",
        "Клавиша отправки",
        Pick(&[
            ("enter", "Enter"),
            ("mod-enter", "Ctrl/⌘+Enter"),
            ("shift-enter", "Shift+Enter")
        ])
    ),
    field!(
        "automations.enabled",
        "Enable automations",
        "Включить автоматизации",
        Toggle
    ),
    field!(
        "automations.workspace_mode",
        "Workspace mode",
        "Режим дерева",
        Workspace
    ),
    field!(
        "automations.reuse_session",
        "Reuse session",
        "Повторно использовать сеанс",
        Toggle
    ),
    field!(
        "automations.skip_delete_confirm",
        "Skip delete confirmation",
        "Удалять без подтверждения",
        Toggle
    ),
    field!(
        "automations.setup_decision",
        "Workspace setup",
        "Подготовка дерева",
        Pick(&[
            ("inherit", "наследовать"),
            ("run", "выполнить"),
            ("skip", "пропустить")
        ])
    ),
    field!("bots.enabled", "Enable bots", "Включить ботов", Toggle),
    field!("bots.bot_name", "Bot name", "Имя бота", Name),
    field!(
        "bots.bot_proactive_scan_cadence",
        "Proactive scan cadence",
        "Период проверки",
        Pick(&[
            ("every 4 hours", "каждые 4 часа"),
            ("every 2 hours", "каждые 2 часа"),
            ("twice daily", "дважды в день"),
            ("mornings", "по утрам")
        ])
    ),
];

pub(super) fn rows(page: usize, l: UiLang) -> Vec<Row> {
    let prefix = match page {
        7 => "agents.automations.",
        12 => "agents.chat.",
        13 => "agents.bots.",
        _ => return vec![],
    };
    FIELDS
        .iter()
        .enumerate()
        .filter(|(_, s)| s.key.starts_with(prefix))
        .map(|(i, s)| Row {
            field: Field::Activity(i),
            label: l.tr(s.en, s.ru).into(),
            section: "",
        })
        .collect()
}

struct Entry {
    saved: Value,
    draft: Value,
    layer: Layer,
}
#[derive(Default)]
pub(super) struct Activity(Vec<Entry>);
fn next<T>(items: &[T], back: bool, is_current: impl Fn(&T) -> bool) -> &T {
    let n = items.len();
    let i = items
        .iter()
        .position(is_current)
        .map_or(if back { n - 1 } else { 0 }, |i| {
            (i + if back { n - 1 } else { 1 }) % n
        });
    &items[i]
}
fn mode(value: &Value) -> &str {
    value
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or(MODES[0].0)
}
fn resolved<'a>(settings: &'a AgentSettings, key: &str) -> Option<&'a Value> {
    let mut parts = key.split('.').skip(1);
    let v = settings.values.get(parts.next()?)?;
    parts.try_fold(v, |v, k| v.get(k))
}
impl Activity {
    pub(super) fn load(paths: &LayerPaths) -> Self {
        let load = |layer| load_layer(paths.path(layer)).unwrap_or_default();
        let raw = LayeredRaw {
            l1: load(Layer::L1),
            l2: load(Layer::L2),
            l3: load(Layer::L3),
            ..Default::default()
        };
        let settings = AgentSettings::resolve(&raw).unwrap_or_default();
        Self(
            FIELDS
                .iter()
                .map(|s| {
                    let saved =
                        resolved(&settings, s.key)
                            .cloned()
                            .unwrap_or_else(|| match s.kind {
                                Workspace => Value::Table(Default::default()),
                                _ => Value::from(""),
                            });
                    // Override a repository value locally rather than editing the shared file.
                    let present = |table: &toml::Table| {
                        let mut parts = s.key.split('.');
                        let Some(v) = table.get(parts.next().unwrap()) else {
                            return false;
                        };
                        parts.try_fold(v, |v, k| v.get(k)).is_some()
                    };
                    let shared = s.key.starts_with("agents.chat.")
                        && !matches!(
                            s.key,
                            "agents.chat.default_surface"
                                | "agents.chat.auto_name"
                                | "agents.chat.idle_stop_minutes"
                        );
                    let layer = if shared && (present(&raw.l2) || present(&raw.l3)) {
                        Layer::L3
                    } else {
                        Layer::L1
                    };
                    Entry {
                        draft: saved.clone(),
                        saved,
                        layer,
                    }
                })
                .collect(),
        )
    }
    pub(super) fn local(&self, i: usize) -> bool {
        self.0[i].layer == Layer::L3
    }
    pub(super) fn value(&self, i: usize, l: UiLang) -> Control {
        let v = &self.0[i].draft;
        let label = |opts: &[(&'static str, &'static str)], value: &str| {
            Control::Drop(
                opts.iter()
                    .find(|p| p.0 == value)
                    .map_or_else(|| value.into(), |(en, ru)| l.tr(en, ru).into()),
            )
        };
        match FIELDS[i].kind {
            Toggle => Control::Toggle(v.as_bool().unwrap_or_default()),
            Pick(opts) => label(opts, v.as_str().unwrap_or_default()),
            Minutes if v.as_integer() == Some(0) => Control::Drop(l.tr("never", "никогда").into()),
            Minutes => Control::Drop(v.to_string()),
            Workspace => label(MODES, mode(v)),
            Name => Control::Text(v.as_str().unwrap_or_default().into()),
        }
    }
    pub(super) fn change(&mut self, i: usize, enter: bool, back: bool) -> Option<String> {
        let entry = &mut self.0[i];
        let v = &mut entry.draft;
        match FIELDS[i].kind {
            Toggle => *v = (!v.as_bool().unwrap_or_default()).into(),
            Minutes => *v = (*next(MINUTES, back, |m| Some(*m) == v.as_integer())).into(),
            Pick(opts) => *v = next(opts, back, |p| Some(p.0) == v.as_str()).0.into(),
            Workspace => {
                let m = next(MODES, back, |p| p.0 == mode(v)).0;
                if m == mode(&entry.saved) {
                    v.clone_from(&entry.saved)
                } else {
                    v.as_table_mut()
                        .expect("workspace object")
                        .insert("mode".into(), m.into());
                }
            }
            Name => return enter.then(|| v.as_str().unwrap_or_default().into()),
        }
        None
    }
    pub(super) fn assign(&mut self, i: usize, text: &str) -> bool {
        let name = text.trim();
        if !(1..=64).contains(&name.chars().count()) || text.chars().any(char::is_control) {
            return false;
        }
        self.0[i].draft = name.into();
        true
    }
    pub(super) fn reset(&mut self, i: usize) {
        let e = &mut self.0[i];
        if matches!(FIELDS[i].kind, Workspace) {
            if let Some(t) = e.draft.as_table_mut() {
                t.remove("mode");
            }
        } else if let Some(default) = resolved(
            &AgentSettings::resolve(&LayeredRaw::default()).expect("registered defaults"),
            FIELDS[i].key,
        ) {
            e.draft = default.clone();
        }
    }
    pub(super) fn dirty(&self) -> usize {
        self.0.iter().filter(|e| e.draft != e.saved).count()
    }
    pub(super) fn discard(&mut self) {
        for e in &mut self.0 {
            e.draft.clone_from(&e.saved);
        }
    }
    pub(super) fn accept(&mut self) {
        for e in &mut self.0 {
            e.saved.clone_from(&e.draft);
        }
    }
    pub(super) fn persist(&self, paths: &LayerPaths) -> anyhow::Result<()> {
        for (spec, e) in FIELDS.iter().zip(&self.0) {
            if e.saved != e.draft {
                save_setting(
                    paths.path(e.layer),
                    e.layer,
                    Writer::InteractiveTui,
                    spec.key,
                    e.draft.clone(),
                )?;
            }
        }
        Ok(())
    }
}
