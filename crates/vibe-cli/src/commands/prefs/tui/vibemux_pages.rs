#![deny(unsafe_code)]
//! Embedded multiplexer pages. The host owns persistence and preview application.
use super::registry::PageDecl;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::ui::{DangerModalState, DangerOutcome},
};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers};
use vibe_settings::{
    loader::LayeredRaw,
    vibemux::{self, DockVisibility, Preferences, RibbonMode},
};

pub const GROUP_VIBEMUX: &str = "vibe.prefs.vibemux";
pub(crate) const PAGES: [(&str, &str, &str); 4] = [
    ("keys", "Keys & leader", "Клавиши и вход"),
    ("appearance", "Appearance & behavior", "Вид и поведение"),
    ("grids", "Desktop grids", "Сетки столов"),
    ("restore", "Restore", "Восстановление"),
];
pub(crate) fn index(id: &str) -> Option<usize> {
    if id == GROUP_VIBEMUX {
        return Some(0);
    }
    PAGES
        .iter()
        .position(|p| id.strip_prefix("vibe.prefs.vibemux.") == Some(p.0))
}
pub(crate) fn title(page: usize, l: UiLang) -> &'static str {
    let (_, en, ru) = PAGES[page.min(3)];
    l.tr(en, ru)
}
pub(crate) fn pages(l: UiLang) -> Vec<PageDecl> {
    let mut pages = vec![PageDecl::new(GROUP_VIBEMUX, "vibemux", "").with_weight(26)];
    for (i, (id, en, ru)) in PAGES.iter().enumerate() {
        pages.push(
            PageDecl::new(format!("{GROUP_VIBEMUX}.{id}"), l.tr(en, ru), "")
                .with_parent(GROUP_VIBEMUX)
                .with_weight(i as u32),
        );
    }
    pages
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub prefs: Preferences,
    /// Embedded controls stored alongside the typed L1 preferences.
    pub theme: usize,
    pub mouse: bool,
    pub slim: bool,
    pub broadcast: bool,
    pub program: String,
    pub direct: bool,
    repeat_ms: u32,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            prefs: vibemux::resolve(LayeredRaw::new(), "").expect("valid built-in defaults"),
            theme: 2,
            mouse: true,
            slim: true,
            broadcast: false,
            program: String::new(),
            direct: false,
            repeat_ms: 500,
        }
    }
}
const THEMES: [&str; 3] = ["dark", "light", "system"];
fn mouse_value(layer: &toml::Table) -> Option<bool> {
    layer.get("vibemux")?.get("mouse")?.as_bool()
}
impl Draft {
    pub(super) fn load(raw: LayeredRaw, repo: &str) -> Result<Self, String> {
        Self::load_with_config(
            raw,
            repo,
            vibe_mux::model::options::config_path().as_deref(),
        )
    }
    fn load_with_config(
        raw: LayeredRaw,
        repo: &str,
        path: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let mut d = Self::default();
        // Mirror the server's global assignments without executing startup commands.
        if let Some(source) = path.and_then(|p| std::fs::read_to_string(p).ok()) {
            for line in source.lines() {
                let Ok(parsed) = vibe_mux::bus::parser::parse(line) else {
                    continue;
                };
                let [cmd] = parsed.commands.as_slice() else {
                    continue;
                };
                if cmd.spec.name != "set-option"
                    || cmd.args.first().map(String::as_str) != Some("repeat-time")
                    || !cmd.value('t').unwrap_or_default().is_empty()
                {
                    continue;
                }
                if cmd.has('u') {
                    d.repeat_ms = 500;
                } else if let Some(ms) = cmd.args.get(1).and_then(|v| v.parse().ok()) {
                    d.repeat_ms = ms;
                }
            }
        }
        if let Some(t) = raw.l1.get("vibemux") {
            d.program = t
                .get("restore")
                .and_then(|v| v.get("program"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .into();
            d.direct = t
                .get("direct_keys")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if let Some(theme) = t.get("theme").and_then(toml::Value::as_str)
                && let Some(i) = THEMES.iter().position(|v| *v == theme)
            {
                d.theme = i;
            }
            for (key, value) in [("slim", &mut d.slim), ("broadcast", &mut d.broadcast)] {
                if let Some(v) = t.get(key).and_then(toml::Value::as_bool) {
                    *value = v;
                }
            }
        }
        d.mouse = [&raw.l3, &raw.l2, &raw.l1]
            .into_iter()
            .find_map(mouse_value)
            .unwrap_or(d.mouse);
        d.prefs = vibemux::resolve(raw, repo)?;
        Ok(d)
    }
    fn values(&self) -> anyhow::Result<toml::Value> {
        let mut t = toml::Value::try_from(&self.prefs)?;
        let table = t.as_table_mut().expect("preferences table");
        table.insert("theme".into(), THEMES[self.theme].into());
        for (k, v) in [
            ("direct_keys", self.direct),
            ("mouse", self.mouse),
            ("slim", self.slim),
            ("broadcast", self.broadcast),
        ] {
            table.insert(k.into(), v.into());
        }
        Ok(t)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Leader,
    Backup,
    Repeat,
    ShowRibbon,
    Direct,
    KeySet,
    Theme,
    Ribbon,
    Dock,
    Motion,
    Mouse,
    Slim,
    Broadcast,
    Grids,
    Program,
}
use Field::*;
pub(crate) fn fields(page: usize) -> &'static [Field] {
    match page {
        0 => &[Leader, Backup, Repeat, ShowRibbon, Direct, KeySet],
        1 => &[Theme, Ribbon, Dock, Motion, Mouse, Slim, Broadcast],
        3 => &[Program],
        _ => &[Grids],
    }
}
impl Field {
    pub(crate) fn label(self, l: UiLang) -> &'static str {
        match self {
            Leader => l.tr("Leader key", "Клавиша входа"),
            Backup => l.tr("Backup key", "Запасной вход"),
            Repeat => l.tr("Repeat window", "Окно для повтора"),
            ShowRibbon => l.tr("Show ribbon on leader", "Лента по клавише входа"),
            Direct => l.tr("Direct keys", "Прямые клавиши"),
            KeySet => l.tr("Key set", "Набор клавиш"),
            Theme => l.tr("Theme", "Тема"),
            Ribbon => l.tr("Ribbon mode", "Режим ленты"),
            Dock => "Dock",
            Motion => l.tr("Reduce motion", "Меньше движения"),
            Mouse => l.tr("Mouse", "Мышь"),
            Slim => l.tr("Slim bar", "Тонкая строка"),
            Broadcast => l.tr("Broadcast", "Ввод во все окна"),
            Program => "restore.program",
            Grids => l.tr("Desktop grids", "Сетки столов"),
        }
    }
    pub(crate) fn editable(self) -> bool {
        !matches!(self, Backup | Repeat | ShowRibbon | KeySet | Grids)
    }
    pub(crate) fn value(self, d: &Draft, l: UiLang) -> String {
        let yes = |b| l.tr(if b { "yes" } else { "no" }, if b { "да" } else { "нет" });
        match self {
            Leader => if d.prefs.leader == vibemux::Leader::CtrlB {
                "Ctrl+B"
            } else {
                "F12"
            }
            .into(),
            Backup => if d.prefs.leader == vibemux::Leader::CtrlB {
                l.tr("F12 · disabled", "F12 · выключен")
            } else {
                "Ctrl+B"
            }
            .into(),
            Repeat => format!(
                "{} {}",
                (f64::from(d.repeat_ms) / 1000.)
                    .to_string()
                    .replace('.', l.tr(".", ",")),
                l.tr("s", "с")
            ),
            ShowRibbon => yes(true).into(),
            Program => d.program.clone(),
            Direct => if d.direct {
                l.tr("enabled", "включены")
            } else {
                l.tr("disabled", "выключены")
            }
            .into(),
            KeySet => "vibemux (tmux)".into(),
            Theme => [
                l.tr("Dark", "Тёмная"),
                l.tr("Light", "Светлая"),
                l.tr("System", "Как в системе"),
            ][d.theme.min(2)]
            .into(),
            Ribbon => match d.prefs.ribbon_mode {
                RibbonMode::AutoHide => l.tr("Hide", "Скрывать"),
                RibbonMode::TabsOnly => l.tr("Tabs", "Вкладки"),
                RibbonMode::Expanded => l.tr("Expanded", "Раскрыта"),
            }
            .into(),
            Dock => match d.prefs.dock_visibility {
                DockVisibility::Always => l.tr("Always", "Всегда"),
                DockVisibility::AutoHide => l.tr("Hide", "Скрывать"),
                DockVisibility::Off => l.tr("Off", "Выкл."),
            }
            .into(),
            Motion => yes(d.prefs.reduced_motion).into(),
            Mouse => yes(d.mouse).into(),
            Slim => yes(d.slim).into(),
            Broadcast => yes(d.broadcast).into(),
            Grids => l.tr("Open Grid Editor", "Открыть редактор сеток").into(),
        }
    }
    fn reset(self, d: &mut Draft) {
        let defaults = Draft::default();
        match self {
            Program => d.program.clear(),
            Leader => d.prefs.leader = defaults.prefs.leader,
            Ribbon => d.prefs.ribbon_mode = defaults.prefs.ribbon_mode,
            Dock => d.prefs.dock_visibility = defaults.prefs.dock_visibility,
            Motion => d.prefs.reduced_motion = defaults.prefs.reduced_motion,
            Theme => d.theme = defaults.theme,
            Direct => d.direct = defaults.direct,
            Mouse => d.mouse = defaults.mouse,
            Slim => d.slim = defaults.slim,
            Broadcast => d.broadcast = defaults.broadcast,
            _ => (),
        }
    }
    fn step(self, d: &mut Draft, back: bool) {
        let next = |i| (i + if back { 2 } else { 1 }) % 3;
        match self {
            Leader => {
                d.prefs.leader = if d.prefs.leader == vibemux::Leader::CtrlB {
                    vibemux::Leader::F12
                } else {
                    vibemux::Leader::CtrlB
                }
            }
            Theme => d.theme = next(d.theme),
            Ribbon => {
                d.prefs.ribbon_mode = [
                    RibbonMode::AutoHide,
                    RibbonMode::TabsOnly,
                    RibbonMode::Expanded,
                ][next(d.prefs.ribbon_mode as usize)]
            }
            Dock => {
                d.prefs.dock_visibility = [
                    DockVisibility::Always,
                    DockVisibility::AutoHide,
                    DockVisibility::Off,
                ][next(d.prefs.dock_visibility as usize)]
            }
            Motion => d.prefs.reduced_motion = !d.prefs.reduced_motion,
            Direct => d.direct = !d.direct,
            Mouse => d.mouse = !d.mouse,
            Slim => d.slim = !d.slim,
            Broadcast => d.broadcast = !d.broadcast,
            _ => (),
        }
    }
}
#[derive(Default)]
pub(crate) struct VibemuxPagesState {
    pub draft: Draft,
    saved: Draft,
    reset_mouse: bool,
    pub selected: [usize; 4],
    pub editing: Option<String>,
    pub confirm_reset: Option<(Field, DangerModalState)>,
    pub received: bool,
}
#[derive(Debug, PartialEq)]
pub(crate) enum Intent {
    Changed,
    Save,
    OpenGridEditor,
}
impl VibemuxPagesState {
    /// Host supplies effective preferences and session preview values on entry.
    pub(crate) fn sync(&mut self, live: &Draft) {
        if !self.reset_mouse && self.draft == self.saved && self.confirm_reset.is_none() {
            if self.draft.prefs.leader != live.prefs.leader {
                self.received = false;
            }
            self.draft = live.clone();
            self.saved = live.clone();
        }
    }
    /// Call only after the host has successfully applied/persisted the draft.
    pub(super) fn discard(&mut self) {
        self.reset_mouse = false;
        self.draft = self.saved.clone();
        self.received = false;
    }
    pub(super) fn persist(
        &mut self,
        path: &std::path::Path,
        shared: &std::path::Path,
        local: &std::path::Path,
    ) -> anyhow::Result<()> {
        use vibe_settings::{
            loader::{Layer, load_layer},
            persist::write_layer,
        };
        let mut table = load_layer(path)?;
        let mut user_changed = false;
        let mut repository = None;
        if !self.reset_mouse && self.saved.mouse != self.draft.mouse {
            let l3 = load_layer(local)?;
            if mouse_value(&l3).is_some() || mouse_value(&load_layer(shared)?).is_some() {
                repository = Some(l3);
            }
        }
        let before = self.saved.values()?;
        let after = self.draft.values()?;
        // Never promote project grids or trust metadata into the user layer.
        for key in [
            "leader",
            "ribbon_mode",
            "dock_visibility",
            "reduced_motion",
            "theme",
            "direct_keys",
            "mouse",
            "slim",
            "broadcast",
        ] {
            if key == "mouse" && self.reset_mouse {
                continue;
            }
            if before.get(key) != after.get(key) {
                let target = match (key, &mut repository) {
                    ("mouse", Some(layer)) => layer,
                    _ => {
                        user_changed = true;
                        &mut table
                    }
                };
                let section = target
                    .entry("vibemux")
                    .or_insert_with(|| toml::Value::Table(Default::default()));
                section
                    .as_table_mut()
                    .ok_or_else(|| anyhow::anyhow!("invalid vibemux table"))?
                    .insert(key.into(), after[key].clone());
            }
        }
        let changed = self.saved.program != self.draft.program;
        if changed {
            anyhow::ensure!(
                self.draft.program.is_empty()
                    || vibe_settings::vibemux::executable(&self.draft.program),
                "Expected executable on PATH"
            );
            let mux = table
                .entry("vibemux")
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .ok_or_else(|| anyhow::anyhow!("invalid vibemux"))?;
            let restore = mux
                .entry("restore")
                .or_insert_with(|| toml::Value::Table(Default::default()))
                .as_table_mut()
                .ok_or_else(|| anyhow::anyhow!("invalid restore"))?;
            if self.draft.program.is_empty() {
                restore.remove("program");
            } else {
                restore.insert("program".into(), self.draft.program.clone().into());
            }
        }
        if user_changed || changed {
            write_layer(path, &table, Layer::L1)?;
        }
        if let Some(layer) = repository {
            write_layer(local, &layer, Layer::L3)?;
        }
        if self.reset_mouse {
            // The agents writer rejects mux keys. Use the same typed layer writer as edits.
            let l2 = mouse_value(&load_layer(shared)?);
            let mut l3 = load_layer(local)?;
            let target = if mouse_value(&l3).is_some() {
                Some((local, Layer::L3, &mut l3))
            } else if l2.is_none() && mouse_value(&table).is_some() {
                Some((path, Layer::L1, &mut table))
            } else {
                None
            };
            if let Some((file, layer, raw)) = target {
                raw.get_mut("vibemux")
                    .and_then(toml::Value::as_table_mut)
                    .ok_or_else(|| anyhow::anyhow!("invalid vibemux table"))?
                    .remove("mouse");
                write_layer(file, raw, layer)?;
            }
            self.draft.mouse = mouse_value(&load_layer(local)?)
                .or(l2)
                .or(mouse_value(&load_layer(path)?))
                .unwrap_or(true);
        }
        Ok(())
    }
    pub(crate) fn saved(&mut self) {
        self.reset_mouse = false;
        self.saved = self.draft.clone();
    }
    pub(crate) fn dirty(&self) -> usize {
        fields(0)
            .iter()
            .chain(fields(1))
            .chain(fields(3))
            .filter(|f| {
                (**f == Mouse && self.reset_mouse)
                    || f.value(&self.draft, UiLang::En) != f.value(&self.saved, UiLang::En)
                        && f.editable()
            })
            .count()
    }
    pub(crate) fn key(&mut self, page: usize, key: KeyEvent) -> Option<Intent> {
        if key.kind != KeyEventKind::Press {
            return None;
        }
        if page == 3
            && let Some(text) = &mut self.editing
        {
            match key.code {
                K::Esc => self.editing = None,
                K::Enter if text.is_empty() || vibe_settings::vibemux::executable(text) => {
                    self.draft.program = self.editing.take().unwrap()
                }
                K::Backspace => {
                    text.pop();
                }
                K::Char(c)
                    if key.modifiers.is_empty()
                        && (c.is_ascii_alphanumeric()
                            || "_+".contains(c)
                            || c == '-' && !text.is_empty()) =>
                {
                    text.push(c)
                }
                _ => (),
            }
            return Some(Intent::Changed);
        }
        if let Some((field, modal)) = &mut self.confirm_reset {
            match modal.handle_key(key) {
                DangerOutcome::Cancelled => self.confirm_reset = None,
                DangerOutcome::Confirmed => {
                    if *field == Mouse {
                        self.reset_mouse = true;
                    }
                    field.reset(&mut self.draft);
                    self.received = false;
                    self.confirm_reset = None;
                }
                DangerOutcome::Pending => (),
            }
            return Some(Intent::Changed);
        }
        let leader = match self.draft.prefs.leader {
            vibemux::Leader::CtrlB => {
                key.code == K::Char('b') && key.modifiers == KeyModifiers::CONTROL
            }
            vibemux::Leader::F12 => key.code == K::F(12) && key.modifiers.is_empty(),
        };
        if page == 0 && leader {
            self.received = true;
            return Some(Intent::Changed);
        }
        let rows = fields(page);
        let selected = &mut self.selected[page.min(3)];
        *selected = (*selected).min(rows.len() - 1);
        let field = rows[*selected];
        match key.code {
            K::Down => *selected = (*selected + 1) % rows.len(),
            K::Up => *selected = (*selected + rows.len() - 1) % rows.len(),
            K::Home => *selected = 0,
            K::End => *selected = rows.len() - 1,
            K::Delete | K::F(3) if field.editable() => {
                self.confirm_reset = Some((field, DangerModalState::new()))
            }
            K::Enter if field == Program => self.editing = Some(self.draft.program.clone()),
            K::Enter if field == Grids => return Some(Intent::OpenGridEditor),
            K::Enter | K::Right | K::Left | K::Char(' ') if field.editable() => {
                if field == Mouse {
                    self.reset_mouse = false;
                }
                field.step(&mut self.draft, key.code == K::Left);
                self.received = false;
            }
            K::F(2) => return Some(Intent::Save),
            K::Char('s') if key.modifiers == KeyModifiers::CONTROL => return Some(Intent::Save),
            _ => return None,
        }
        Some(Intent::Changed)
    }
}

#[cfg(test)]
#[path = "vibemux_pages_tests.rs"]
mod tests;
