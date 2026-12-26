#![deny(unsafe_code)]
mod hosts;
use super::{
    settings_agents_pages::{
        self as pages,
        Field::{self, *},
    },
    state::PrefsApp,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::ui::{DangerModalState, DangerOutcome},
    workspace_tui::agents_stage::settings::Settings,
};
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEventKind};
use std::collections::BTreeMap;

pub(super) struct Host {
    pub icon: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub status: &'static str,
    pub count: &'static str,
    pub path: &'static str,
    pub address: &'static str,
    pub key: &'static str,
    pub public_key: Option<&'static str>,
    pub trusted: bool,
}
#[derive(Default)]
pub(crate) struct AgentsPagesState {
    pub(super) security: Option<super::agents_security::Snapshot>,
    pub(super) draft: Settings,
    pub(super) default_shell: String,
    pub(super) saved: Settings,
    pub(super) notices: pages::Notices,
    pub(super) saved_notices: pages::Notices,
    pub(super) target_windows: bool,
    pub(super) controls_loaded: bool,
    pub(super) search_history: bool,
    pub(super) activity: super::agents_activity::Activity,
    pub(super) selected: [usize; pages::PAGES.len() + 1],
    pub(super) offset: [usize; pages::PAGES.len() + 1],
    pub(super) edit: Option<String>,
    pub(super) hosts: Vec<Host>,
    pub(super) host_index: usize,
    pub(super) adding_host: Option<String>,
    pub(super) local_shells: bool,
    pub(super) host_confirm: Option<super::agents_host_key::Contact>,
    #[cfg(test)]
    pub(super) test_state: Option<std::path::PathBuf>,
    pub(super) usage: Option<[usize; 3]>,
    pub(super) awake_by: Option<String>,
    pub(super) reset_confirm: Option<DangerModalState>,
    // The stage only stores provider IDs; never invent agent names or dates.
    pub(super) details: BTreeMap<String, (String, String)>,
    pub(super) dirty: usize,
    commit: bool,
    revoke: bool,
    pub(super) layer_info: bool,
}
const SCROLL: &[usize] = &[5000, 10000, 25000, 50000];
fn step(value: usize, choices: &[usize], back: bool) -> usize {
    let i = choices.iter().position(|v| *v == value).unwrap_or(0);
    choices[(i + if back { choices.len() - 1 } else { 1 }) % choices.len()]
}
#[derive(PartialEq)]
pub(super) enum Value {
    Toggle(bool),
    Drop(String),
    Radio(usize, Vec<&'static str>),
    Segments(usize),
    Text(String),
    Action,
}
impl Field {
    pub(super) fn value(self, s: &Settings, l: UiLang) -> Value {
        use Value::*;
        match self {
            Teams => Radio(
                s.teams_mode,
                vec![
                    l.tr("Off", "Выключено"),
                    l.tr("In one process", "В одном процессе"),
                    l.tr("Separate agents in Roster", "Отдельными агентами в Составе"),
                ],
            ),
            Notifications => Toggle(s.notifications),
            Activity(_) | Notice(_) | Muted | TargetWindows => Action,
            Outside => Radio(
                [1, 0, 2][s.outside_set],
                vec![
                    l.tr("no", "нет"),
                    l.tr("failures only", "только сбои"),
                    l.tr("yes", "да"),
                ],
            ),
            Launch(i) => Toggle(s.launch[i].1),
            Bell => Toggle(s.bell),
            Wrap => Toggle(s.wrap),
            Shell => Drop(if s.shell.is_empty() {
                l.tr("default", "по умолчанию").into()
            } else {
                s.shell.clone()
            }),
            Args => Text(s.args.clone()),
            Scroll => Segments(s.scrollback),
            Speed => Drop(format!(
                "{} {}",
                s.speed,
                l.tr("lines per notch", "строки за щелчок")
            )),
            Cursor => Radio(
                match s.appearance.cursor {
                    5 | 6 => 1,
                    3 | 4 => 2,
                    _ => 0,
                },
                vec![
                    l.tr("block", "блок"),
                    l.tr("bar", "черта"),
                    l.tr("underline", "подчёркивание"),
                ],
            ),
            Blink => Toggle(s.appearance.blink),
            Copy => Toggle(s.copy_on_select),
            Separators => Text(s.separators.clone()),
            Guard => Toggle(s.guard),
            History => Toggle(s.history),
            Threshold => Drop(format!("{} {}", s.threshold / 1024, l.tr("KB", "КБ"))),
            Ring => Drop(format!("{} {}", s.ring, l.tr("entries", "записей"))),
            Click => Drop(
                [
                    l.tr("menu", "меню действий"),
                    l.tr("open", "открыть"),
                    l.tr("none", "ничего"),
                ][s.click.min(2)]
                .into(),
            ),
            Preview => Toggle(s.load_link_preview),
            Policy => Radio(
                s.policy.min(2),
                vec![
                    l.tr("ask", "спрашивать"),
                    l.tr("allow", "разрешать"),
                    l.tr("deny", "запрещать"),
                ],
            ),
            Reset | SearchHistory | DeleteIndex => Action,
            Trim => Toggle(s.trim),
            Right => Toggle(s.right),
            Middle => Toggle(s.middle),
            Limit => Text(s.limit().count.to_string()),
            Awake => Radio(
                s.awake.min(2),
                vec![
                    l.tr("no", "нет"),
                    l.tr("while agents work", "пока агенты работают"),
                    l.tr("always", "всегда"),
                ],
            ),
            Sleep => Toggle(s.sleep != 0),
            SleepMinutes => Text(s.sleep_minutes.to_string()),
            Screen => Toggle(s.screen),
            Follow => Toggle(s.follow),
            Bright => Toggle(s.appearance.bright.unwrap_or(true)),
            Dim => Toggle(s.appearance.inactive_dim),
            Unc => Text(s.unc_hosts.clone()),
            Windows => Drop(s.windows.clone()),
            Powershell => Drop(s.powershell.clone()),
        }
    }
    fn change(self, s: &mut Settings, back: bool) {
        match self {
            Launch(i) if s.launch[i].0 != "shell" => s.launch[i].1 ^= true,
            Teams => s.teams_mode = step(s.teams_mode, &[0, 1, 2], back),
            Notifications => s.notifications ^= true,
            Outside => s.outside_set = step(s.outside_set, &[1, 0, 2], back),
            Windows => pages::cycle(
                &mut s.windows,
                &["powershell.exe", "cmd.exe", "bash.exe"],
                back,
            ),
            Powershell => pages::cycle(
                &mut s.powershell,
                &["auto", "powershell.exe", "pwsh.exe"],
                back,
            ),
            Bell => s.bell ^= true,
            Wrap => s.wrap ^= true,
            Scroll => s.scrollback = step(s.scrollback, SCROLL, back),
            Speed => s.cycle_speed(back),
            Cursor => {
                s.appearance.cursor = step(s.appearance.cursor as usize, &[2, 6, 4], back) as u16
            }
            Blink => s.appearance.blink ^= true,
            Copy => s.copy_on_select ^= true,
            Guard => s.guard ^= true,
            History => s.history ^= true,
            Threshold => s.threshold = step(s.threshold, &[8192, 16384, 32768, 65536], back),
            Ring => s.ring = step(s.ring, &[10, 25, 50, 100], back),
            Click => s.click = step(s.click, &[0, 1, 2], back),
            Preview => s.load_link_preview ^= true,
            Policy => s.policy = step(s.policy, &[0, 1, 2], back),
            Trim => s.trim ^= true,
            Right => s.right ^= true,
            Middle => s.middle ^= true,
            Awake => s.awake = step(s.awake, &[0, 1, 2], back),
            Sleep => s.sleep = if s.sleep == 0 { s.sleep_minutes } else { 0 },
            Screen => s.screen ^= true,
            Follow => s.follow ^= true,
            Bright => s.appearance.bright = Some(!s.appearance.bright.unwrap_or(true)),
            Dim => s.appearance.inactive_dim ^= true,
            Limit if s.limit().editable => {
                s.limit = if back {
                    s.limit.saturating_sub(1)
                } else {
                    s.limit.saturating_add(1)
                }
                .clamp(16, 1024)
            }
            _ => {}
        }
    }
    fn assign(self, s: &mut Settings, text: String) -> bool {
        match self {
            Shell => s.shell = text,
            Args => s.args = text,
            Separators => {
                s.separators = if text.is_empty() {
                    Settings::default().separators
                } else {
                    text
                }
            }
            Unc => s.unc_hosts = text,
            SleepMinutes => {
                let Ok(n @ 1..=1440) = text.parse::<usize>() else {
                    return false;
                };
                s.sleep_minutes = n;
                if s.sleep != 0 {
                    s.sleep = n;
                }
            }
            Scroll | Limit => {
                let Ok(n) = text.parse::<usize>() else {
                    return false;
                };
                if self == Limit && (16..=1024).contains(&n) && s.limit().editable {
                    s.limit = n
                } else if self == Scroll && (1..=100000).contains(&n) {
                    s.scrollback = n
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }
}
impl AgentsPagesState {
    pub(crate) fn sync(&mut self, live: &Settings) {
        self.default_shell = std::env::var("SHELL").unwrap_or_default();
        if self.dirty == 0
            && self.reset_confirm.is_none()
            && self.edit.is_none()
            && self.adding_host.is_none()
        {
            self.controls_loaded = false;
            self.saved = live.clone();
            self.discard();
        }
    }
    pub(super) fn discard(&mut self) {
        self.activity.discard();
        self.notices = self.saved_notices.clone();
        self.draft = self.saved.clone();
        self.dirty = 0;
        self.edit = None;
        self.adding_host = None;
        self.host_index = self.host_index.min(self.hosts.len().saturating_sub(1));
    }
    pub(super) fn save(&mut self) {
        if self.dirty > 0 {
            self.saved = self.draft.clone();
            self.saved_notices = self.notices.clone();
            self.commit |= self.dirty > self.activity.dirty();
            self.activity.accept();
            self.dirty = 0;
        }
    }
    pub(crate) fn flush(&mut self, live: &mut Settings) -> bool {
        let changed = self.commit || self.revoke;
        if std::mem::take(&mut self.revoke) {
            live.grants.retain(|g| !self.saved.grants.contains(g));
            self.saved.grants = live.grants.clone();
            self.draft.grants = live.grants.clone();
            self.recount();
        }
        if std::mem::take(&mut self.commit) {
            self.draft.grants = live.grants.clone();
            self.draft.effective = live.effective;
            *live = self.draft.clone();
            self.saved = self.draft.clone();
        }
        changed
    }
    fn recount(&mut self) {
        let mut seen = Vec::new();
        for i in (0..7).chain([11]) {
            for row in pages::rows(i, UiLang::En, &self.draft, true, true) {
                let f = row.field;
                if !seen.contains(&f)
                    && f.value(&self.draft, UiLang::En) != f.value(&self.saved, UiLang::En)
                {
                    seen.push(f)
                }
            }
        }
        self.dirty = usize::from(
            self.draft
                .launch
                .iter()
                .map(|x| &x.0)
                .ne(self.saved.launch.iter().map(|x| &x.0)),
        ) + seen.len()
            + self.activity.dirty()
            + usize::from(self.notices != self.saved_notices)
            + usize::from(
                !self.draft.notifications && self.draft.outside_set != self.saved.outside_set,
            )
            + usize::from(self.draft.grants != self.saved.grants)
            + usize::from(self.draft.launch_host != self.saved.launch_host);
    }
}
impl PrefsApp {
    pub(super) fn save_agents(&mut self) -> bool {
        if let Err(e) = pages::persist_controls(self, &self.agents.saved, &self.agents.draft) {
            self.flash = Some(format!(
                "{}: {e}",
                self.lang.tr("Save failed", "Не удалось сохранить")
            ));
            return false;
        }
        self.agents.save();
        true
    }
    pub(super) fn agent_page(&self) -> Option<usize> {
        pages::index(self.open_page.as_deref()?)
    }
    pub(super) fn agent_captures(&self) -> bool {
        self.agents.edit.is_some()
            || self.agents.adding_host.is_some()
            || self.agents.reset_confirm.is_some()
            || self.agents.host_confirm.is_some()
    }
    pub(super) fn agent_input(&mut self, event: &Event) -> Option<Control<super::AppEvent>> {
        let Event::Key(k) = event else { return None };
        let page = self.agent_page()?;
        if k.kind != KeyEventKind::Press {
            return Some(Control::Unchanged);
        }
        self.load_controls();
        let a = &mut self.agents;
        if a.host_confirm.is_some() {
            super::agents_host_key::handle(self, k.code, |s| {
                crate::commands::workspace_tui::clipboard::write(s).is_ok()
            });
            return Some(Control::Changed);
        }
        if let Some(m) = &mut a.reset_confirm {
            match m.handle_key(*k) {
                DangerOutcome::Cancelled => a.reset_confirm = None,
                DangerOutcome::Confirmed => {
                    a.reset_confirm = None;
                    a.draft.grants.clear();
                    a.details.clear();
                    a.revoke = true;
                    a.recount()
                }
                _ => {}
            }
            return Some(Control::Changed);
        }
        let rows = a.page_rows(page, self.lang);
        let last = rows.len().saturating_sub(1);
        let i = a.selected[page].min(last);
        let f = rows.get(i).map_or(Reset, |r| r.field);
        if let Some(text) = &mut a.edit {
            match k.code {
                K::Esc => a.edit = None,
                K::Enter => {
                    if let Activity(i) = f {
                        if a.activity.assign(i, text) {
                            a.edit = None;
                            self.flash = None;
                            a.recount();
                        } else {
                            self.flash = Some(
                                self.lang
                                    .tr(
                                        "Name: 1–64 printable characters",
                                        "Имя: 1–64 печатных символа",
                                    )
                                    .into(),
                            );
                        }
                    } else if f == Muted {
                        a.notices.muted = text
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        a.edit = None;
                        a.recount();
                    } else if f.assign(&mut a.draft, text.clone()) {
                        a.edit = None;
                        self.flash = None;
                        a.recount()
                    } else {
                        self.flash = Some(
                            self.lang
                                .tr("Number outside bounds", "Число вне диапазона")
                                .into(),
                        )
                    }
                }
                K::Backspace => {
                    text.pop();
                }
                K::Char(c) if !c.is_control() && text.len() < 1024 => text.push(c),
                _ => {}
            }
            return Some(Control::Changed);
        }
        self.flash = None;
        match k.code {
            K::F(1 | 7) | K::Char('/') => self.open_search(),
            K::Char('s')
                if k.modifiers
                    .contains(ratatui_crossterm::crossterm::event::KeyModifiers::CONTROL) =>
            {
                self.save_agents();
            }
            K::F(2) | K::Char('a') => {
                self.save_agents();
            }
            K::F(3) | K::Char('r') => self.confirm(false),
            K::F(5) | K::Char('l') => a.layer_info ^= true,
            K::F(10) | K::Char('q') => return Some(self.request_leave(true)),
            K::Tab | K::BackTab => self.form_focused = !self.form_focused,
            K::Up | K::Down if !self.form_focused && a.dirty > 0 => {
                return Some(self.request_leave(false));
            }
            _ if !self.form_focused => return None,
            code if matches!(page, 9 | 10) && code != K::Esc => {
                let offset = &mut a.offset[page];
                match code {
                    K::Up => *offset = offset.saturating_sub(1),
                    K::Down => *offset = offset.saturating_add(1),
                    K::Home => *offset = 0,
                    K::End => *offset = usize::MAX,
                    K::Enter => a.security = None,
                    _ => return None,
                }
            }
            K::Esc => return Some(self.request_leave(false)),
            K::Left | K::Right | K::Up | K::Down
                if matches!(f, Launch(_))
                    && (matches!(k.code, K::Left | K::Right) || !k.modifiers.is_empty()) =>
            {
                let j = if matches!(k.code, K::Left | K::Up) {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(a.draft.launch.len() - 1)
                };
                if !rows.is_empty() {
                    a.draft.launch.swap(i, j);
                    a.selected[page] = j;
                    a.recount();
                }
            }
            K::Enter if f == DeleteIndex => self.update_history(false, true),
            K::Enter | K::Char(' ') | K::Left | K::Right if f == SearchHistory => {
                let enabled = !a.search_history;
                self.update_history(enabled, false);
            }
            K::Down => a.selected[page] = (i + 1).min(last),
            K::Up => a.selected[page] = i.saturating_sub(1),
            K::PageDown => a.selected[page] = (i + 7).min(last),
            K::PageUp => a.selected[page] = i.saturating_sub(7),
            K::Home => a.selected[page] = 0,
            K::End => a.selected[page] = last,
            K::Char('x') if f != Reset => {
                let defaults = Settings::default();
                if let Activity(i) = f {
                    a.activity.reset(i);
                } else if let Notice(name) = f {
                    if a.notices.flags[name] != (name != "shell-bell") {
                        a.notices.toggle(name);
                    }
                } else if f == Muted {
                    a.notices.muted.clear();
                } else if let Launch(n) = f {
                    if a.draft.launch[n].0 != "shell" {
                        a.draft.launch[n].1 = true
                    }
                } else {
                    let target = f.value(&defaults, self.lang);
                    match target {
                        Value::Text(ref t) if f != Limit => {
                            f.assign(&mut a.draft, t.clone());
                        }
                        _ if f == Limit && a.draft.limit().editable => {
                            a.draft.limit = defaults.limit
                        }
                        _ if f == Shell => a.draft.shell.clear(),
                        _ => {
                            for _ in 0..4 {
                                if f.value(&a.draft, self.lang) == target {
                                    break;
                                }
                                f.change(&mut a.draft, false)
                            }
                        }
                    }
                }
                a.recount()
            }
            K::Enter | K::Char(' ') | K::Left | K::Right => {
                let enter = matches!(k.code, K::Enter | K::Char(' '));
                match f {
                    _ if rows.is_empty() => {}
                    Launch(_) if k.code == K::Enter => {}
                    Reset if k.code == K::Enter && !a.draft.grants.is_empty() => {
                        a.reset_confirm = Some(DangerModalState::new())
                    }
                    Activity(i) => a.edit = a.activity.change(i, enter, k.code == K::Left),
                    Notice(name) => a.notices.toggle(name),
                    Muted if enter => a.edit = Some(a.notices.muted.join(", ")),
                    TargetWindows => a.target_windows ^= true,
                    Teams if a.windows() => {
                        a.draft.teams_mode =
                            step(a.draft.teams_mode.min(1), &[0, 1], k.code == K::Left)
                    }
                    Shell if enter => a.edit = Some(a.draft.shell.clone()),
                    Scroll if enter => a.edit = Some(String::new()),
                    Limit if enter && a.draft.limit().editable => a.edit = Some(String::new()),
                    _ => {
                        if let Value::Text(t) = f.value(&a.draft, self.lang)
                            && enter
                            && f != Limit
                        {
                            a.edit = Some(t)
                        } else {
                            f.change(&mut a.draft, k.code == K::Left)
                        }
                    }
                }
                a.recount()
            }
            _ => return None,
        }
        Some(Control::Changed)
    }
}

#[test]
fn idle_sleep_edits_preserve_delay_while_disabled() {
    let mut s = Settings::default();
    assert!(!SleepMinutes.assign(&mut s, "0".into()));
    assert!(!SleepMinutes.assign(&mut s, "1441".into()));
    assert!(SleepMinutes.assign(&mut s, "17".into()));
    assert_eq!(s.sleep, 0);
    Sleep.change(&mut s, false);
    assert_eq!(s.sleep, 17);
    assert!(SleepMinutes.assign(&mut s, "1440".into()));
    assert_eq!(s.sleep, 1440);
    Sleep.change(&mut s, false);
    assert_eq!((s.sleep, s.sleep_minutes), (0, 1440));
}
