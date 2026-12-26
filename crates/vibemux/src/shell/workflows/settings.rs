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
}
use super::sessions::Canvas;
use Setting::*;
const QUICK: [Setting; 10] = [
    Ribbon, Dock, Leader, Motion, Theme, All, Mouse, Slim, Broadcast, Grids,
];
const GROUPS: [&[Setting]; 3] = [
    &[Ribbon, Dock, Motion, Theme, Mouse, Slim, Broadcast],
    &[Leader],
    &[Grids],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsIntent {
    Preview(Setting, Preview),
    OpenPage,
    OpenGridEditor,
}

pub struct Settings {
    pub repeat_ms: u64,
    pub direct: bool,
    pub program: String,
    pub draft: Preview,
    pub selected: Setting,
    pub terminal: Terminal,
    received: bool,
    pub confirm_reset: Option<Setting>,
    pub confirm_yes: bool,
}

impl Preview {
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
            All | Grids | Restore => return "",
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
            if key.code == K::Delete && !matches!(self.selected, All | Grids | Restore) {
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
        match setting {
            Leader => {
                self.draft.leader = LeaderKey::CtrlB;
                self.received = false;
            }
            Ribbon => self.draft.ribbon = RibbonMode::AutoHide,
            Dock => self.draft.dock = DockMode::Always,
            Motion => self.draft.reduce_motion = false,
            Theme => self.draft.theme = Appearance::System,
            Mouse => self.draft.mouse = true,
            Slim => self.draft.slim = true,
            Broadcast => self.draft.broadcast = false,
            All | Grids | Restore => (),
        }
    }
    #[rustfmt::skip]
    fn reset_modal(&self, c: &mut Canvas, l: UiLang) {
        let Some(setting) = self.confirm_reset else { return };
        let mut defaults = Self::new(self.draft, self.terminal);
        defaults.reset(setting);
        let name = match setting {
            Leader => l.tr("Leader key", "Клавиша входа"), Ribbon => l.tr("Ribbon", "Лента"),
            Dock => "Dock", Motion => l.tr("Reduce motion", "Меньше движения"),
            Theme => l.tr("Theme", "Тема"), Mouse => l.tr("Mouse", "Мышь"),
            Slim => l.tr("Slim bar", "Тонкая строка"), Broadcast => l.tr("Broadcast", "Ввод во все окна"), _ => "",
        };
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
        c.text(x+2, y+3, &format!("{name}: {} -> {}", self.draft.label(setting,l), defaults.draft.label(setting,l)), TXT, CARD, true);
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
            repeat_ms: 500,
            direct: false,
            program: String::new(),
            terminal,
            selected: Leader,
            received: false,
            confirm_reset: None,
            confirm_yes: false,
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
                self.received = false;
                d.leader = match d.leader {
                    LeaderKey::CtrlB => LeaderKey::F12,
                    LeaderKey::F12 => LeaderKey::CtrlB,
                }
            }
            Motion => d.reduce_motion = !d.reduce_motion,
            Theme => {
                d.theme = match d.theme {
                    Appearance::Dark => Appearance::Light,
                    Appearance::Light => Appearance::System,
                    Appearance::System => Appearance::Dark,
                }
            }
            Mouse => d.mouse = !d.mouse,
            Slim => d.slim = !d.slim,
            Broadcast => d.broadcast = !d.broadcast,
            Grids => return SettingsIntent::OpenGridEditor,
            All | Restore => return SettingsIntent::OpenPage,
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
        for (x, y, label, on, k, id) in [
            (2, 2, l.tr("Mouse", "Мышь"), d.mouse, l.tr("M", "М"), 6),
            (
                2,
                3,
                l.tr("Slim bar", "Тонкая строка"),
                d.slim,
                l.tr("S", "Т"),
                7,
            ),
            (
                2,
                4,
                l.tr("Reduce motion", "Меньше движения"),
                d.reduce_motion,
                l.tr("R", "Д"),
                3,
            ),
            (
                81,
                2,
                l.tr("Broadcast", "Ввод во все окна"),
                d.broadcast,
                l.tr("B", "Ш"),
                8,
            ),
        ] {
            if on {
                c.text(x, y, " ━● ", BG, TEAL, true);
            } else {
                c.text(x, y, " ●━ ", DIM, CARD2, true);
            }
            let end = c.text(x + 5, y, label, TXT, CARD, false);
            hit(RibbonTarget::Command(id), x, y, c.badge(end + 1, y, k));
        }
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
        for (y, key, label, id) in [
            (2, Theme, l.tr("Theme", "Тема"), 4),
            (3, Ribbon, l.tr("Ribbon", "Лента"), 0),
        ] {
            c.text(33, y, label, DIM, CARD, false);
            let mut x = 39;
            let (options, active) = self.draft.segments(l, key);
            for (i, title) in options.iter().enumerate() {
                x = if i == active {
                    c.badge(x, y, title)
                } else {
                    c.text(x, y, &format!(" {title} "), TXT, CARD2, false)
                } + 1;
            }
            hit(RibbonTarget::Command(id), 33, y, x);
        }
        c.text(33, 4, l.tr("Desktop grid", "Сетка стола"), DIM, CARD, false);
        hit(RibbonTarget::Command(9), 33, 4, c.text(46, 4, l.tr(" Three columns ▾ ", " Три колонки ▾ "), TXT, CARD2, false));
        c.text(81, 3, l.tr("Key: ", "Вход: "), DIM, CARD, false);
        hit(RibbonTarget::Command(2), 81, 3, c.text(87, 3, &format!(" {} ▾ ", self.draft.leader()), TXT, CARD2, false));
        c.text(81, 4, l.tr("⚙ All settings…", "⚙ Все настройки…"), ACC, CARD, true);
        hit(RibbonTarget::Command(5), 81, 4, c.badge(99, 4, ","));
        c.text(2, 6, l.tr("Changes appear immediately · Esc — hide ribbon", "Изменения видны сразу · Esc — скрыть ленту"), DIM, CARD, false);
        self.reset_modal(&mut c, l);
        hits
    }
    #[rustfmt::skip]
    pub fn page(&self, l: UiLang, origin: &str, extra: &[&[KeyEvent]], area: Rect, b: &mut Buffer) {
        let a = area.intersection(b.area);
        let (w, h) = (a.width, a.height);
        let mut c = Canvas(a, b, self.draft.tier);
        if w < 10 || h < 5 {
            return;
        }
        c.fill(Rect::new(0, 0, w, h), PANEL);
        c.fill(Rect::new(0, 0, w, 1), BAR);
        let cats = [
            ("◐", l.tr("Appearance", "Внешний вид")),
            ("⌨", l.tr("Keys", "Клавиши")),
            ("▦", l.tr("Grids", "Сетки")),
            ("▤", l.tr("Windows and desktops", "Окна и столы")),
            ("▧", l.tr("Clipboard and copy", "Буфер и копирование")),
            ("◎", l.tr("Mouse", "Мышь")),
            ("▣", l.tr("Terminal", "Терминал")),
            ("⇆", l.tr("Clients and sizes", "Клиенты и размеры")),
            ("⚑", l.tr("Hooks", "Хуки")),
            ("≡", l.tr("Config file", "Файл настроек")),
            ("✦", l.tr("Plugins", "Плагины")),
            ("↻", l.tr("Restore","Восстановление")),
            ("⋯", l.tr("All tmux options", "Все параметры tmux")),
        ];
        let category = GROUPS
            .iter()
            .position(|g| g.contains(&self.selected))
            .unwrap_or(if self.selected==Restore {11}else{12});
        let title = if category == 1 {
            l.tr("Leader", "Вход")
        } else {
            cats[category].1
        };
        let end = c.text(2, 0, l.tr("Settings", "Настройки"), TXT, BAR, true);
        c.text(end + 1, 0, &format!("▸ {} ▸ {title}", cats[category].1), DIM, BAR, false);
        if w >= 80 {
            c.text(w - 42, 0, l.tr("Enter — edit · Esc — back", "Enter — изменить · Esc — назад"), DIM, BAR, false);
        }
        if w >= 38 {
            c.panel(Rect::new(w - 36, 2, 34, 3), FAINT, CARD, false);
            c.text(w - 34, 3, l.tr("⌕ Filter settings", "⌕ Фильтр настроек"), DIM, CARD, false);
        }
        let x = if w >= 84 { 32 } else { 2 };
        if x == 32 {
            for (i, (ic, name)) in cats.iter().enumerate() {
                let y = 3 + i as u16 * 2;
                let sel = i == category;
                let bg = if sel { SEL } else { PANEL };
                if sel {
                    c.fill(Rect::new(1, y, 28, 1), SEL);
                    c.text(1, y, "▌", ACC, bg, false);
                }
                c.text(3, y, ic, if sel { ACC } else { DIM }, bg, true);
                c.text(5, y, name, if sel { TXT } else { DIM }, bg, sel);
            }
            for y in 2..h - 2 {
                c.text(30, y, "│", FAINT, PANEL, false);
            }
        }
        c.text(x + 1, 6, title, TXT, PANEL, true);
        let mut row = |i: u16, label: &str, value: &str, sel: bool| {
            let y = 9 + i * 2;
            let bg = if sel { SEL } else { PANEL };
            if sel {
                c.fill(Rect::new(x, y, w - x - 2, 1), SEL);
            }
            c.text(x + 1, y, &format!("{} {label}", if sel { ">" } else { " " }), if sel { TXT } else { DIM }, bg, sel);
            c.text((w - 3).saturating_sub(value.chars().count() as u16).max(x + 1), y, value, if sel { ACC } else { TXT }, bg, sel);
        };
        if category == 1 {
            let backup = if self.draft.leader() == "F12" {
                "Ctrl+B"
            } else {
                l.tr("F12 · disabled", "F12 · выключен")
            };
            let show = l.tr("Show ribbon on leader", "Показывать ленту по нажатию входа");
            let set = l.tr("vibemux (based on tmux)", "vibemux (на основе tmux)");
            row(0, l.tr("Leader key", "Клавиша входа"), self.draft.leader(), true);
            row(1, l.tr("Backup key", "Запасной вход"), backup, false);
            row(2, l.tr("Repeat window", "Окно для повтора"), &format!("{} {}",(self.repeat_ms as f64/1000.).to_string().replace(".",l.tr(".",",")),l.tr("s","с")), false);
            row(3, show, l.tr("yes", "да"), false);
            row(4, l.tr("Direct keys", "Прямые клавиши"), if self.direct {l.tr("enabled","включены")} else {l.tr("disabled", "выключены")}, false);
            row(5, l.tr("Key set", "Набор клавиш"), set, false);
            c.text(x + 1, 7, l.tr("The key that starts all vibemux commands.", "Клавиша, после которой работают все команды vibemux."), DIM, PANEL, false);
            self.inspector(&mut c, x, l, extra);
            let source = match origin {
                "L1" | "" => l.tr(
                    "default · ~/.config/vibemux/vibemux.conf does not set it",
                    "по умолчанию · ~/.config/vibemux/vibemux.conf не задаёт",
                ),
                _ => l.tr("configured", "задано в настройках"),
            };
            c.fill(Rect::new(0, h - 3, w, 1), BAR);
            c.text(2, h - 3, &format!("tmux: prefix · {}: {} · {source}", l.tr("current", "сейчас"), self.draft.leader()), DIM, BAR, false);
        } else if category==11 { row(0,"restore.program",&self.program,true);
        } else if category==12 {row(0,cats[12].1,"Enter",true);
        } else if category == 2 {
            row(0, l.tr("Desktop grids", "Сетки столов"), l.tr("Grid Editor", "Редактор сеток"), true);
        } else {
            let d = self.draft;
            let mut option = |i, k, label| row(i, label, d.label(k, l), k == self.selected);
            option(0, Theme, l.tr("Theme", "Тема"));
            option(1, Ribbon, l.tr("Ribbon", "Лента"));
            option(2, Dock, "Dock");
            option(3, Motion, l.tr("Reduce motion", "Меньше движения"));
            option(4, Mouse, l.tr("Mouse", "Мышь"));
            option(5, Slim, l.tr("Slim bar", "Тонкая строка"));
            option(6, Broadcast, l.tr("Broadcast", "Ввод во все окна"));
        }
        c.footer(
            PANEL,
            &[
                ("↑↓", l.tr("select", "выбор")),
                ("Enter", l.tr("edit", "изменить")),
                ("Tab", l.tr("categories", "к разделам")),
                ("/", l.tr("filter", "фильтр")),
                ("Del", l.tr("reset", "сбросить")),
                ("Esc", l.tr("back", "назад")),
            ],
        );
        self.reset_modal(&mut c, l);
    }
    #[rustfmt::skip]
    fn inspector(&self, c: &mut Canvas, x: u16, l: UiLang, extra: &[&[KeyEvent]]) {
        let audit = self.audit(extra);
        c.panel(Rect::new(x, 22, c.0.width - x - 2, 9), FAINT, CARD, false);
        c.text(x+2, 23, &format!("{} · {}",l.tr("Key check", "Проверка клавиши"),self.draft.leader()), TXT,CARD,true);
        let prompt = l.tr("Press {key} to test", "Нажмите {key} для проверки").replace("{key}", self.draft.leader());
        let checks = [
            if audit.errors.is_empty() { l.tr("No catalogue conflicts", "Конфликтов в каталоге нет") } else { l.tr("Key conflicts", "Конфликты клавиш") },
            if self.received { l.tr("Terminal delivers the key (tested by pressing)", "Терминал доставляет его (проверено нажатием)") } else { &prompt },
            l.tr("Testing does not enable the backup key.", "Проверка не включает запасной вход."),
            if self.draft.leader == LeaderKey::CtrlB { l.tr("Inside tmux: Ctrl+B may be intercepted", "Внутри tmux: Ctrl+B может перехватываться") } else { l.tr("F12 is the active leader key", "F12 — активная клавиша входа") },
        ];
        for (i,msg) in checks.iter().enumerate() { c.text(x+2,25+i as u16,msg,TXT,CARD,false); }
        if audit.warning.is_some() { c.text(x+2,29,l.tr("Konsole may intercept Shift+Arrows", "Konsole перехватывает Shift+стрелки"),AMBER,CARD,false); }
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
