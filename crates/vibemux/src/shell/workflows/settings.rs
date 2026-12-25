//! Both entry points edit a client draft. The host owns preview rollback and persistence.
use crate::input::{InputRouter, KeyEvent, KeyEventKind, LeaderKey};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use vibe_tui_kit::{
    UiLang, UiTier,
    collision::{Audit, Terminal, audit_catalogue},
    widgets::{RibbonItem, RibbonMode, RibbonTarget, SettingsPage},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockMode {
    Always,
    Hide,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preview {
    pub ribbon: RibbonMode,
    pub dock: DockMode,
    pub leader: LeaderKey,
    pub reduce_motion: bool,
    pub tier: UiTier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Ribbon,
    Dock,
    Leader,
    Motion,
    Theme,
    Grids,
    All,
}
use Setting::*;
const QUICK: [Setting; 6] = [Ribbon, Dock, Leader, Motion, Theme, All];
const GROUPS: [&[Setting]; 3] = [&[Ribbon, Dock, Motion, Theme], &[Leader], &[Grids]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsIntent {
    Preview(Setting, Preview),
    OpenPage,
    OpenGridEditor,
}

pub struct Settings {
    pub draft: Preview,
    pub selected: Setting,
    pub terminal: Terminal,
    received: bool,
}

impl Settings {
    pub fn new(draft: Preview, terminal: Terminal) -> Self {
        Self {
            draft,
            terminal,
            selected: Leader,
            received: false,
        }
    }

    pub fn activate(&mut self, option: Setting) -> SettingsIntent {
        let d = &mut self.draft;
        match option {
            Ribbon => {
                d.ribbon = match d.ribbon {
                    RibbonMode::AutoHide => RibbonMode::TabsOnly,
                    RibbonMode::TabsOnly => RibbonMode::Expanded,
                    _ => RibbonMode::AutoHide,
                }
            }
            Dock => {
                d.dock = match d.dock {
                    DockMode::Always => DockMode::Hide,
                    DockMode::Hide => DockMode::Off,
                    DockMode::Off => DockMode::Always,
                }
            }
            Leader => {
                d.leader = match d.leader {
                    LeaderKey::CtrlB => LeaderKey::F12,
                    LeaderKey::F12 => LeaderKey::CtrlB,
                }
            }
            Motion => d.reduce_motion = !d.reduce_motion,
            Theme => {
                d.tier = if d.tier == UiTier::T3 {
                    UiTier::T0
                } else {
                    UiTier::T3
                }
            }
            Grids => return SettingsIntent::OpenGridEditor,
            All => return SettingsIntent::OpenPage,
        }
        SettingsIntent::Preview(option, *d)
    }

    pub fn command(&mut self, target: RibbonTarget) -> Option<SettingsIntent> {
        let RibbonTarget::Command(i) = target else {
            return None;
        };
        Some(self.activate(*QUICK.get(i)?))
    }

    /// Run before prefix routing while the key inspector has focus.
    pub fn receipt(&mut self, key: KeyEvent) -> bool {
        let f12 = LeaderKey::F12.key();
        let hit = self.selected == Leader
            && key.kind == KeyEventKind::Press
            && key.code == f12.code
            && key.modifiers == f12.modifiers;
        self.received |= hit;
        hit
    }

    pub fn audit(&self, extra: &[&[KeyEvent]]) -> Audit {
        let catalogue = InputRouter::new(self.draft.leader).catalogue();
        let mut bindings: Vec<_> = catalogue.iter().map(Vec::as_slice).collect();
        bindings.extend_from_slice(extra);
        audit_catalogue(&bindings, self.draft.leader, self.terminal)
    }

    fn option(&self, key: Setting, l: UiLang) -> (&'static str, &'static str) {
        let d = self.draft;
        match key {
            Ribbon => (
                l.tr("Ribbon", "Лента"),
                match d.ribbon {
                    RibbonMode::AutoHide => l.tr("Auto-hide", "Автоскрытие"),
                    RibbonMode::TabsOnly => l.tr("Tabs", "Вкладки"),
                    RibbonMode::Expanded => l.tr("Expanded", "Развёрнута"),
                    RibbonMode::Compact => l.tr("Compact", "Компактная"),
                },
            ),
            Dock => (
                "Dock",
                match d.dock {
                    DockMode::Always => l.tr("Always", "Всегда"),
                    DockMode::Hide => l.tr("Hide", "Скрывать"),
                    DockMode::Off => l.tr("Off", "Выкл."),
                },
            ),
            Leader => (
                l.tr("Leader", "Префикс"),
                if d.leader == LeaderKey::CtrlB {
                    "Ctrl+B"
                } else {
                    "F12"
                },
            ),
            Motion => (
                l.tr("Reduce motion", "Меньше движения"),
                if d.reduce_motion {
                    l.tr("On", "Вкл.")
                } else {
                    l.tr("Off", "Выкл.")
                },
            ),
            Theme => (
                l.tr("Theme", "Тема"),
                if d.tier == UiTier::T3 {
                    "Rosé Pine T3"
                } else {
                    l.tr("Mono T0", "Моно T0")
                },
            ),
            Grids => ("vibemux.grids", l.tr("Grid Editor", "Редактор сеток")),
            All => (l.tr("All settings…", "Все настройки…"), ""),
        }
    }

    pub fn ribbon(&self, l: UiLang, area: Rect, buf: &mut Buffer) -> Vec<(RibbonTarget, Rect)> {
        let labels = QUICK.map(|key| {
            let (name, value) = self.option(key, l);
            if key == All {
                name.to_owned()
            } else {
                format!("{name}: {value}")
            }
        });
        let item = |title| RibbonItem {
            title,
            icon: "",
            key_tip: "",
        };
        let commands = labels.each_ref().map(|s| item(s.as_str()));
        vibe_tui_kit::widgets::Ribbon {
            tier: self.draft.tier,
            mode: RibbonMode::Expanded,
            revealed: true,
            show_tips: false,
            tabs: &[item(l.tr("Settings", "Настройки"))],
            active_tab: 0,
            commands: &commands,
        }
        .render_with_hits(area, buf)
    }

    /// `origin` describes the effective value, not necessarily the writable layer.
    pub fn page(
        &self,
        l: UiLang,
        origin: &str,
        extra: &[&[KeyEvent]],
        area: Rect,
        buf: &mut Buffer,
    ) {
        let category = GROUPS
            .iter()
            .position(|g| g.contains(&self.selected))
            .unwrap_or(0);
        let group = GROUPS[category];
        let selected = group.iter().position(|&k| k == self.selected).unwrap_or(0);
        let options: Vec<_> = group.iter().map(|&k| self.option(k, l)).collect();
        let help = match group[selected] {
            Ribbon => l.tr(
                "Auto-hide / Tabs / Expanded",
                "Автоскрытие / Вкладки / Развёрнута",
            ),
            Dock => l.tr("Always / Hide / Off", "Всегда / Скрывать / Выкл."),
            Leader => "Ctrl+B / F12",
            Motion => l.tr("Disable transitions", "Отключить переходы"),
            Theme => l.tr("Rosé Pine T3 / Mono T0", "Rosé Pine T3 / Моно T0"),
            Grids => l.tr("Enter: open Grid Editor", "Enter: открыть редактор сеток"),
            All => unreachable!(),
        };
        let mut inspector = format!("{}\n\n{help}", options[selected].0);
        if self.selected == Leader {
            let audit = self.audit(extra);
            let status = l.tr("Key conflicts", "Конфликты клавиш");
            let test = if self.received {
                l.tr("F12 received", "F12 получена")
            } else {
                l.tr("Press F12 to test", "Нажмите F12 для проверки")
            };
            inspector.push_str(&format!("\n\ns7  {status}: {}\n{test}", audit.errors.len()));
            if audit.warning.is_some() {
                inspector.push_str(l.tr(
                    "\nKonsole may intercept Shift+Arrows",
                    "\nKonsole перехватывает Shift+стрелки",
                ));
            }
        }
        SettingsPage {
            tier: self.draft.tier,
            lang: l,
            categories: &[
                l.tr("Appearance", "Внешний вид"),
                l.tr("Keys", "Клавиши"),
                l.tr("Grids", "Сетки"),
            ],
            category,
            options: &options,
            selected,
            inspector: &inspector,
            origin: &format!("{}: {origin}", l.tr("Source", "Источник")),
        }
        .render(area, buf);
    }
}
