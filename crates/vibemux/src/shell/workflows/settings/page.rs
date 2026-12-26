#![deny(unsafe_code)]
use super::*;

// Categories without dedicated controls link to the option inspector.
const GROUPS: [&[Setting]; 13] = [
    &[Theme, Ribbon, Dock, Motion, Mouse, Slim, Broadcast],
    &[Leader],
    &[Grids],
    &[All],
    &[All],
    &[Mouse],
    &[All],
    &[All],
    &[All],
    &[All],
    &[All],
    &[Restore],
    &[All],
];
fn category_step(h: u16) -> u16 {
    if h >= 31 { 2 } else { 1 }
}
fn row_step(h: u16) -> u16 {
    if h >= 25 { 2 } else { 1 }
}

fn explanation(setting: Setting, l: UiLang) -> &'static str {
    match setting {
        Leader => l.tr(
            "Press this key before a command.",
            "Нажмите эту клавишу перед командой.",
        ),
        Theme => l.tr(
            "Choose the desktop color scheme.",
            "Выберите цветовую схему рабочего стола.",
        ),
        Ribbon => l.tr(
            "Choose when to show the command ribbon.",
            "Выберите, когда показывать ленту команд.",
        ),
        Dock => l.tr(
            "Choose when to show the Dock.",
            "Выберите, когда показывать Dock.",
        ),
        Motion => l.tr(
            "Skip animations when switching views.",
            "Отключите анимацию при смене вида.",
        ),
        Mouse => l.tr(
            "Use the mouse to select and move windows.",
            "Выбирайте и перемещайте окна мышью.",
        ),
        Slim => l.tr(
            "Use a compact status bar.",
            "Используйте компактную строку состояния.",
        ),
        Broadcast => l.tr(
            "Send keyboard input to all windows.",
            "Отправляйте ввод с клавиатуры во все окна.",
        ),
        Grids => l.tr(
            "Edit the desktop window layout.",
            "Измените расположение окон на столе.",
        ),
        Restore => l.tr(
            "Choose the program to run when restoring a session.",
            "Выберите программу для восстановления сеанса.",
        ),
        All => l.tr(
            "Inspect and edit all tmux options.",
            "Просмотрите и измените параметры tmux.",
        ),
    }
}

impl Settings {
    pub(crate) fn open_appearance(&mut self) {
        self.choose(0);
        self.sidebar = false;
    }
    fn category(&self) -> usize {
        self.category.unwrap_or_else(|| match self.selected {
            Leader => 1,
            Grids => 2,
            Restore => 11,
            All => 12,
            _ => 0,
        })
    }
    fn choose(&mut self, index: usize) {
        self.category = Some(index);
        self.selected = GROUPS[index][0];
    }
    pub(crate) fn leave_sidebar(&mut self) {
        self.category = None;
        self.sidebar = false;
    }
    pub(crate) fn navigate(&mut self, key: K) -> bool {
        match key {
            K::Left | K::Tab | K::BackTab => {
                self.category = Some(self.category());
                self.sidebar = key == K::Left || !self.sidebar;
            }
            K::Right | K::Enter | K::Char(' ') if self.sidebar => self.sidebar = false,
            K::Up | K::Down if self.sidebar => {
                self.choose(step(self.category(), GROUPS.len(), key))
            }
            K::Up | K::Down if self.category.is_some() => {
                let rows = GROUPS[self.category()];
                let i = rows
                    .iter()
                    .position(|v| *v == self.selected)
                    .unwrap_or_default();
                self.selected = rows[step(i, rows.len(), key)];
            }
            _ => return self.sidebar,
        }
        true
    }
    pub(crate) fn click(&mut self, x: u16, y: u16, w: u16, h: u16) {
        if self.confirm_reset.is_some() || w < 10 || y >= h.saturating_sub(3) {
            return;
        }
        if w >= 84 && (1..29).contains(&x) {
            if let Some(i) = hit(y, 3, category_step(h), GROUPS.len()) {
                self.choose(i);
                self.sidebar = true;
            }
        } else if x >= if w >= 84 { 32 } else { 2 } && x < w - 2 {
            let rows = GROUPS[self.category()];
            if let Some(i) = hit(y, 9, row_step(h), rows.len()) {
                self.category = Some(self.category());
                self.selected = rows[i];
                self.sidebar = false;
            }
        }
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
        let category = self.category();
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
                let y = 3 + i as u16 * category_step(h);
                let sel = i == category;
                let bg = if sel { SEL } else { PANEL };
                if sel {
                    c.fill(Rect::new(1, y, 28, 1), SEL);
                    c.text(1, y, if self.sidebar {">"} else {"▌"}, ACC, bg, false);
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
            let y = 9 + i * row_step(h);
            let sel = sel && !self.sidebar;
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
        } else if category==5 {row(0,cats[5].1,self.draft.label(Mouse,l),true);
        } else if self.selected==All {row(0,cats[12].1,"Enter",true);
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
        c.fill(Rect::new(0, h - 2, w, 1), BAR);
        c.text(2,h-2, explanation(self.selected,l),TXT,BAR,false);
        c.footer(
            PANEL,
            &[
                ("↑↓", l.tr("select", "выбор")),
                ("Enter", if self.sidebar {l.tr("open", "открыть")} else {l.tr("edit", "изменить")}),
                ("Tab", if self.sidebar {l.tr("controls", "к параметрам")} else {l.tr("categories", "к разделам")}),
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
fn step(i: usize, n: usize, key: K) -> usize {
    if key == K::Down {
        (i + 1) % n
    } else {
        (i + n - 1) % n
    }
}
fn hit(y: u16, start: u16, stride: u16, n: usize) -> Option<usize> {
    (0..n).find(|i| start + *i as u16 * stride == y)
}
