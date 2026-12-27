#![deny(unsafe_code)]
//! Both entry points edit a client draft. The host owns preview rollback and persistence.
use crate::input::{InputRouter, KeyCode as K, KeyEvent, KeyEventKind, LeaderKey};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_tui_kit::{
    UiLang, UiTier,
    collision::{Audit, Terminal, audit_catalogue},
    theme::{mix_color, palette::*},
    widgets::{RibbonMode, RibbonTarget},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
    System,
}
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
    pub mouse: bool,
    pub slim: bool,
    pub broadcast: bool,
    pub theme: Appearance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Ribbon,
    Dock,
    Leader,
    Motion,
    Theme,
    Grids,
    Restore,
    All,
    Mouse,
    Slim,
    Broadcast,
    BaseIndex,
    Border,
    Passthrough,
    History,
    WindowSize,
    ConfigFile,
    DefaultGrid,
    DesktopMode,
    ConfirmClose,
    Clipboard,
    FollowMouse,
    SelectionModifier,
    HandOver,
    ResizeHud,
    LaunchShow,
    DirectKeys,
    AllowList,
    TrustedRepos,
}
use super::sessions::Canvas;
use Setting::*;
mod registry;
pub(crate) use registry::SETTINGS;
mod controls;
mod page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsIntent {
    Preview(Setting, Preview),
    OpenPage,
    OpenGridEditor,
}

pub struct Settings {
    pub(crate) controls: controls::Controls,
    pub repeat_ms: u64,
    pub direct: bool,
    pub program: String,
    pub draft: Preview,
    pub selected: Setting,
    pub terminal: Terminal,
    category: Option<usize>,
    sidebar: bool,
    pub(crate) filter: Option<String>,
    received: bool,
    pub confirm_reset: Option<Setting>,
    pub confirm_yes: bool,
}

impl Preview {
    pub(crate) fn choice(&self, setting: Setting) -> &'static str {
        match setting {
            Leader => {
                if self.leader == LeaderKey::F12 {
                    "f12"
                } else {
                    "ctrl-b"
                }
            }
            Ribbon => match self.ribbon {
                RibbonMode::TabsOnly => "tabs-only",
                RibbonMode::Expanded => "expanded",
                _ => "auto-hide",
            },
            Dock => match self.dock {
                DockMode::Hide => "auto-hide",
                DockMode::Off => "off",
                DockMode::Always => "always",
            },
            Theme => match self.theme {
                Appearance::Dark => "dark",
                Appearance::Light => "light",
                Appearance::System => "system",
            },
            _ => unreachable!(),
        }
    }
    fn leader(&self) -> &'static str {
        if self.leader == LeaderKey::CtrlB {
            "Ctrl+B"
        } else {
            "F12"
        }
    }
    fn segments(&self, l: UiLang, key: Setting) -> ([&'static str; 3], usize) {
        if key == Theme {
            (
                [
                    l.tr("Dark", "Тёмная"),
                    l.tr("Light", "Светлая"),
                    l.tr("System", "Как в системе"),
                ],
                self.theme as usize,
            )
        } else {
            (
                [
                    l.tr("Hide", "Скрывать"),
                    l.tr("Tabs", "Вкладки"),
                    l.tr("Expanded", "Раскрыта"),
                ],
                match self.ribbon {
                    RibbonMode::Expanded => 2,
                    RibbonMode::TabsOnly => 1,
                    _ => 0,
                },
            )
        }
    }
    pub(crate) fn label(&self, setting: Setting, l: UiLang) -> &'static str {
        let on = match setting {
            Leader => return self.leader(),
            Theme | Ribbon => {
                let (labels, active) = self.segments(l, setting);
                return labels[active];
            }
            Dock => {
                return match self.dock {
                    DockMode::Always => l.tr("Always", "Всегда"),
                    DockMode::Hide => l.tr("Hide", "Скрывать"),
                    DockMode::Off => l.tr("Off", "Выкл."),
                };
            }
            Motion => self.reduce_motion,
            Mouse => self.mouse,
            Slim => self.slim,
            Broadcast => self.broadcast,
            _ => return "Enter",
        };
        if on {
            l.tr("On", "Вкл.")
        } else {
            l.tr("Off", "Выкл.")
        }
    }
}

fn reset_hint(l: UiLang, yes: bool) -> &'static str {
    if yes {
        l.tr(
            "Enter — Reset · Tab — switch · Esc — cancel",
            "Enter — Сбросить · Tab — к кнопке · Esc — отмена",
        )
    } else {
        l.tr(
            "Enter — cancel · Tab — switch · Esc — cancel",
            "Enter — отмена · Tab — к кнопке · Esc — отмена",
        )
    }
}
impl Settings {
    /// Consume every key while confirming; only explicit approval changes the draft.
    pub fn reset_key(&mut self, key: KeyEvent) -> Option<SettingsIntent> {
        if key.kind != KeyEventKind::Press {
            return None;
        }
        let Some(setting) = self.confirm_reset else {
            if key.code == K::Delete
                && !self.selected.inspector_link()
                && !matches!(self.selected, All | Grids | ConfigFile)
            {
                self.confirm_reset = Some(self.selected);
                self.confirm_yes = false;
            }
            return None;
        };
        match key.code {
            K::Esc => self.confirm_reset = None,
            K::Tab | K::BackTab | K::Left | K::Right => self.confirm_yes = !self.confirm_yes,
            K::Enter => {
                self.confirm_reset = None;
                if self.confirm_yes {
                    self.reset(setting);
                    return Some(SettingsIntent::Preview(setting, self.draft));
                }
            }
            _ => (),
        }
        None
    }
    fn reset(&mut self, setting: Setting) {
        let Some(value) = vibe_settings::vibemux::descriptors()
            .get(setting.descriptor().key)
            .and_then(|meta| meta.default.as_ref())
        else {
            if setting.control() && setting != ConfigFile {
                self.controls.reset(setting);
            }
            return;
        };
        let flag = || value.as_bool().expect("boolean setting");
        match setting {
            Motion => self.draft.reduce_motion = flag(),
            Mouse => self.draft.mouse = flag(),
            DirectKeys => self.direct = flag(),
            Slim => self.draft.slim = flag(),
            Broadcast => self.draft.broadcast = flag(),
            Leader | Ribbon | Dock | Theme => self.choose_value(setting, value.as_str().unwrap()),
            _ => (),
        }
    }
    fn choose_value(&mut self, setting: Setting, value: &str) {
        match setting {
            Leader => {
                self.received = false;
                self.draft.leader = if value == "f12" {
                    LeaderKey::F12
                } else {
                    LeaderKey::CtrlB
                };
            }
            Ribbon => {
                self.draft.ribbon = match value {
                    "tabs-only" => RibbonMode::TabsOnly,
                    "expanded" => RibbonMode::Expanded,
                    _ => RibbonMode::AutoHide,
                }
            }
            Dock => {
                self.draft.dock = match value {
                    "auto-hide" => DockMode::Hide,
                    "off" => DockMode::Off,
                    _ => DockMode::Always,
                }
            }
            Theme => {
                self.draft.theme = match value {
                    "dark" => Appearance::Dark,
                    "light" => Appearance::Light,
                    _ => Appearance::System,
                }
            }
            _ => unreachable!(),
        }
    }
    #[rustfmt::skip]
    fn reset_modal(&self, c: &mut Canvas, l: UiLang) {
        let Some(setting) = self.confirm_reset else { return };
        let mut defaults = Self::new(self.draft, self.terminal);
        defaults.reset(setting);
        let name = setting.descriptor().label(l);
        let w = c.0.width.saturating_sub(2).min(68);
        let h = c.0.height.min(11);
        if w < 20 || h < 9 { return }
        let (x, y) = ((c.0.width - w) / 2, (c.0.height - h) / 2);
        let ascii = self.draft.tier == UiTier::T0;
        c.panel(Rect::new(x, y, w, h), RED, CARD, false);
        if ascii {
            let edge = format!("+{}+", "-".repeat(w as usize - 2));
            for yy in [y, y+h-1] { c.text(x, yy, &edge, RED, CARD, true); }
            for yy in y+1..y+h-1 { for xx in [x, x+w-1] { c.text(xx, yy, "|", RED, CARD, true); } }
        }
        c.text(x+2, y+1, &format!("{} {}", if ascii { "!" } else { "⚠" }, l.tr("Reset setting?", "Сбросить настройку?")), RED, CARD, true);
        let (current,default)=if setting == DirectKeys { (if self.direct {"on"} else {"off"},"off") } else if setting.control(){
            let default=setting.control_default();
            (self.controls.value(setting),default)
        }else{(self.draft.label(setting,l),defaults.draft.label(setting,l))};
        c.text(x+2, y+3, &format!("{name}: {current} -> {default}"), TXT, CARD, true);
        c.text(x+2, y+4, l.tr("The default value will replace the current value.", "Текущее значение будет заменено значением по умолчанию."), DIM, CARD, false);
        if setting == Leader { c.text(x+2,y+5,l.tr("Commands will start with Ctrl+B.", "Команды теперь будут начинаться с Ctrl+B."), RED,CARD,true); }
        for (dx, yes, label) in [(2,false,l.tr("Cancel","Отмена")),(24,true,l.tr("Reset","Сбросить"))] {
            let focus = self.confirm_yes == yes;
            c.text(x+dx,y+h-4,&format!("[ {}{label} ]",if focus { if ascii { "> " } else { "▸ " } } else { "" }),if yes { TXT } else { ACC },if yes { RED } else { CARD },focus);
        }
        c.text(x+2,y+h-2,reset_hint(l,self.confirm_yes),DIM,CARD,false);
    }
    pub fn new(draft: Preview, terminal: Terminal) -> Self {
        Self {
            draft,
            controls: Default::default(),
            repeat_ms: 500,
            direct: false,
            program: String::new(),
            terminal,
            selected: Leader,
            category: None,
            sidebar: false,
            filter: None,
            received: false,
            confirm_reset: None,
            confirm_yes: false,
        }
    }

    pub fn activate(&mut self, option: Setting) -> SettingsIntent {
        let d = &mut self.draft;
        match option {
            Leader | Ribbon | Dock | Theme => {
                let choices = vibe_settings::vibemux::choices(option.descriptor().key);
                let current = d.choice(option);
                let pos = choices.iter().position(|v| *v == current).unwrap();
                self.choose_value(option, choices[(pos + 1) % choices.len()]);
            }
            Motion => d.reduce_motion = !d.reduce_motion,
            Mouse => d.mouse = !d.mouse,
            DirectKeys => self.direct = !self.direct,
            Slim => d.slim = !d.slim,
            Broadcast => d.broadcast = !d.broadcast,
            Grids => return SettingsIntent::OpenGridEditor,
            All | Restore => return SettingsIntent::OpenPage,
            _ => self.controls.activate(option),
        }
        SettingsIntent::Preview(option, self.draft)
    }

    pub fn command(&mut self, target: RibbonTarget) -> Option<SettingsIntent> {
        let RibbonTarget::Command(i) = target else {
            return None;
        };
        Some(self.activate(SETTINGS.iter().find(|r| r.quick && r.command == i)?.id))
    }

    /// Run before prefix routing while the key inspector has focus.
    pub fn receipt(&mut self, key: KeyEvent) -> bool {
        let leader = self.draft.leader.key();
        let hit = self.selected == Leader
            && key.kind == KeyEventKind::Press
            && key.code == leader.code
            && key.modifiers == leader.modifiers;
        self.received |= hit;
        hit
    }

    pub fn audit(&self, extra: &[&[KeyEvent]]) -> Audit {
        let catalogue = InputRouter::new(self.draft.leader).catalogue();
        let mut bindings: Vec<_> = catalogue.iter().map(Vec::as_slice).collect();
        bindings.extend_from_slice(extra);
        audit_catalogue(&bindings, self.draft.leader, self.terminal)
    }

    #[rustfmt::skip]
    pub fn ribbon(&self, l: UiLang, area: Rect, b: &mut Buffer) -> Vec<(RibbonTarget, Rect)> {
        let a = area.intersection(b.area);
        let d = self.draft;
        let mut hits = vec![];
        let mut hit = |target, x, y, end: u16| {
            if x < a.width && y < a.height {
                hits.push((target, Rect::new(a.x + x, a.y + y, end.min(a.width) - x, 1)));
            }
        };
        if d.tier == UiTier::T3 {
            for y in a.y..a.bottom() {
                for x in a.x..a.right() {
                    let cell = &mut b[(x, y)];
                    cell.fg = mix_color(cell.fg, cell.bg, 0.6);
                    cell.bg = mix_color(cell.bg, BG, 0.35);
                    if y == a.y.saturating_add(7) {
                        let shadow = mix_color(cell.bg, BG, 0.2);
                        cell.set_char('▀')
                            .set_fg(CARD)
                            .set_bg(shadow);
                    }
                }
            }
        }
        let mut c = Canvas(a, b, d.tier);
        c.fill(Rect::new(0, 0, a.width, 7), CARD);
        let mut x = 2;
        for (i, (tab, k)) in crate::shell::desktop::ribbon::tab_labels(l).enumerate() {
            let start = x;
            x = if i == 6 {
                c.badge(x - 1, 0, tab)
            } else {
                c.text(x, 0, tab, DIM, CARD, false)
            };
            x = c.badge(x + 1, 0, k);
            hit(RibbonTarget::Tab(i), start, 0, x);
            x += 2;
        }
        c.text(96, 0, l.tr("⌕ Search all", "⌕ Поиск везде"), DIM, CARD, false);
        c.badge(110, 0, "Space");
        for x in [30, 78] {
            for y in 2..6 {
                c.text(x, y, "│", FAINT, CARD, false);
            }
        }
        for (x, title) in [
            (2, l.tr("Window", "Окно")),
            (33, l.tr("View", "Вид")),
            (81, l.tr("Work", "Работа")),
        ] {
            c.text(x, 5, title, DIM, CARD, false);
        }
        for item in SETTINGS.iter().filter(|r| r.quick) {
            let key=item.id;
            let label=item.label(l);
            let (x,y,end)=match key {
                Mouse | Slim | Motion | Broadcast => {
                    let (x,y,on,k)=match key {
                        Mouse => (2,2,d.mouse,l.tr("M","М")),
                        Slim => (2,3,d.slim,l.tr("S","Т")),
                        Motion => (2,4,d.reduce_motion,l.tr("R","Д")),
                        _ => (81,2,d.broadcast,l.tr("B","Ш")),
                    };
                    if on { c.text(x,y," ━● ",BG,TEAL,true); } else { c.text(x,y," ●━ ",DIM,CARD2,true); }
                    let end=c.text(x+5,y,label,TXT,CARD,false);
                    (x,y,c.badge(end+1,y,k))
                }
                Theme | Ribbon => {
                    let y=if key==Theme {2} else {3};
                    c.text(33,y,label,DIM,CARD,false);
                    let mut x=39;
                    let (options,active)=d.segments(l,key);
                    for (i,title) in options.iter().enumerate(){
                        x=if i==active {c.badge(x,y,title)} else {c.text(x,y,&format!(" {title} "),TXT,CARD2,false)}+1;
                    }
                    (33,y,x)
                }
                Grids => {
                    c.text(33,4,l.tr("Desktop grid","Сетка стола"),DIM,CARD,false);
                    (33,4,c.text(46,4,l.tr(" Three columns ▾ "," Три колонки ▾ "),TXT,CARD2,false))
                }
                Leader => {
                    c.text(81,3,l.tr("Key: ","Вход: "),DIM,CARD,false);
                    (81,3,c.text(87,3,&format!(" {} ▾ ",d.leader()),TXT,CARD2,false))
                }
                All => {
                    c.text(81,4,l.tr("⚙ All settings…","⚙ Все настройки…"),ACC,CARD,true);
                    (81,4,c.badge(99,4,","))
                }
                BaseIndex|Border|History|Passthrough|WindowSize|ConfigFile|DefaultGrid|DesktopMode|ConfirmClose|Clipboard|FollowMouse|SelectionModifier|HandOver|ResizeHud|LaunchShow|DirectKeys|AllowList|TrustedRepos=>continue,
                Dock | Restore => (81,1,c.text(81,1,&format!("{label}: {}",d.label(key,l)),TXT,CARD,false)),
            };
            hit(RibbonTarget::Command(item.command),x,y,end);
        }
        c.text(2, 6, l.tr("Changes appear immediately · Esc — hide ribbon", "Изменения видны сразу · Esc — скрыть ленту"), DIM, CARD, false);
        self.reset_modal(&mut c, l);
        hits
    }
}

#[test]
fn reset_hint_tracks_focus() {
    for (lang, cancel, reset, rest) in [
        (
            UiLang::En,
            "cancel",
            "Reset",
            " · Tab — switch · Esc — cancel",
        ),
        (
            UiLang::Ru,
            "отмена",
            "Сбросить",
            " · Tab — к кнопке · Esc — отмена",
        ),
    ] {
        assert_eq!(reset_hint(lang, false), format!("Enter — {cancel}{rest}"));
        assert_eq!(reset_hint(lang, true), format!("Enter — {reset}{rest}"));
    }
}
