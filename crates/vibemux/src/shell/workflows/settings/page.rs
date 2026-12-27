#![deny(unsafe_code)]
use super::*;

// Categories without dedicated controls link to the option inspector.
const CATEGORY_COUNT: usize = 13;
fn rows(category: usize) -> Vec<Setting> {
    let mut group: Vec<_> = SETTINGS
        .iter()
        .filter(|r| r.category == category || (category == 5 && r.id == Mouse))
        .collect();
    group.sort_by_key(|r| r.row);
    if group.is_empty() {
        vec![All]
    } else {
        group.into_iter().map(|r| r.id).collect()
    }
}
fn content_x(width: u16) -> u16 {
    if width < 84 { 2 } else { 32 }
}
fn category_step(h: u16) -> u16 {
    if h >= 31 { 2 } else { 1 }
}
fn row_step(h: u16) -> u16 {
    if h >= 25 { 2 } else { 1 }
}

impl Settings {
    pub(crate) fn open_appearance(&mut self) {
        self.filter = None;
        self.choose(0);
        self.sidebar = false;
    }
    fn category(&self) -> usize {
        if self.filter.is_some() {
            return self.selected.descriptor().category;
        }
        self.category
            .unwrap_or_else(|| self.selected.descriptor().category)
    }
    fn choose(&mut self, index: usize) {
        self.category = Some(index);
        self.selected = rows(index)[0];
    }
    pub(crate) fn leave_sidebar(&mut self) {
        self.controls.editing = None;
        self.filter = None;
        self.category = None;
        self.sidebar = false;
    }
    fn visible(&self) -> Vec<Setting> {
        let Some(q) = &self.filter else {
            return rows(self.category());
        };
        let q = q.to_lowercase();
        SETTINGS
            .iter()
            .filter(|d| {
                d.key.contains(&q)
                    || d.tmux_option.is_some_and(|k| k.contains(&q))
                    || [UiLang::En, UiLang::Ru].into_iter().any(|l| {
                        [d.label(l), d.explanation(l)]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&q))
                    })
            })
            .map(|d| d.id)
            .collect()
    }
    fn filter_key(&mut self, key: K) -> bool {
        let q = self.filter.get_or_insert_with(String::new);
        self.sidebar = false;
        match key {
            K::Esc | K::Tab | K::BackTab => {
                self.filter = None;
                self.category = Some(self.selected.descriptor().category);
                self.sidebar = key != K::Esc;
                return true;
            }
            K::Char(c) if !c.is_control() => q.push(c),
            K::Backspace => {
                q.pop();
            }
            K::Up | K::Down => {
                let rows = self.visible();
                if let Some(i) = rows.iter().position(|v| *v == self.selected) {
                    self.selected = rows[step(i, rows.len(), key)];
                }
                return true;
            }
            K::Enter | K::Delete => return self.visible().is_empty(),
            _ => return true,
        }
        if let Some(first) = self.visible().first() {
            self.selected = *first;
        }
        true
    }
    pub(crate) fn navigate(&mut self, key: K) -> bool {
        if self.controls.editing.is_some() {
            self.controls.input(key, self.selected);
            return true;
        }
        if self.filter.is_some() {
            return self.filter_key(key);
        }
        if key == K::Char('/') {
            return self.filter_key(K::Backspace);
        }
        match key {
            K::Left | K::Tab | K::BackTab => {
                self.category = Some(self.category());
                self.sidebar = key == K::Left || !self.sidebar;
            }
            K::Right | K::Enter | K::Char(' ') if self.sidebar => self.sidebar = false,
            K::Up | K::Down if self.sidebar => {
                self.choose(step(self.category(), CATEGORY_COUNT, key))
            }
            K::Up | K::Down if self.category.is_some() => {
                let rows = rows(self.category());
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
    fn scroll(&self, h: u16, rows: &[Setting]) -> usize {
        let count = (h.saturating_sub(12) / row_step(h)).max(1) as usize;
        rows.iter()
            .position(|k| *k == self.selected)
            .unwrap_or_default()
            / count
            * count
    }
    pub(crate) fn click(&mut self, x: u16, y: u16, w: u16, h: u16) {
        if self.controls.editing.is_some()
            || self.confirm_reset.is_some()
            || w < 10
            || y >= h.saturating_sub(3)
        {
            return;
        }
        if w >= 84 && (1..29).contains(&x) {
            if let Some(i) = hit(y, 3, category_step(h), CATEGORY_COUNT) {
                self.filter = None;
                self.choose(i);
                self.sidebar = true;
            }
        } else if x >= content_x(w) && x < w - 2 {
            let rows = self.visible();
            let start = self.scroll(h, &rows);
            if self.category() == 1 && self.filter.is_none() {
                self.selected = match hit(y, 9, row_step(h), 6) {
                    Some(0) => Leader,
                    Some(4) => DirectKeys,
                    _ => return,
                };
                self.sidebar = false;
            } else if let Some(i) = hit(y, 9, row_step(h), rows.len() - start) {
                self.category = Some(self.category());
                self.selected = rows[start + i];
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
            if let Some(q)=&self.filter {c.text(w-34,3,&format!("⌕ {q}▏"),ACC,CARD,true);} else {c.text(w - 34, 3, l.tr("⌕ Filter settings", "⌕ Фильтр настроек"), DIM, CARD, false);}
        }
        let x = content_x(w);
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
        if self.filter.is_none() && category == 1 {
            let backup = if self.draft.leader() == "F12" {
                "Ctrl+B"
            } else {
                l.tr("F12 · disabled", "F12 · выключен")
            };
            let show = l.tr("Show ribbon on leader", "Показывать ленту по нажатию входа");
            let set = l.tr("vibemux (based on tmux)", "vibemux (на основе tmux)");
            row(0, Leader.descriptor().label(l), self.draft.leader(), self.selected==Leader);
            row(1, l.tr("Backup key", "Запасной вход"), backup, false);
            row(2, l.tr("Repeat window", "Окно для повтора"), &format!("{} {}",(self.repeat_ms as f64/1000.).to_string().replace(".",l.tr(".",",")),l.tr("s","с")), false);
            row(3, show, l.tr("yes", "да"), false);
            row(4, l.tr("Direct keys", "Прямые клавиши"), if self.direct {l.tr("enabled","включены")} else {l.tr("disabled", "выключены")}, self.selected==DirectKeys);
            row(5, l.tr("Key set", "Набор клавиш"), set, false);
            c.text(x + 1, 7, l.tr("The key that starts all vibemux commands.", "Клавиша, после которой работают все команды vibemux."), DIM, PANEL, false);
            if self.selected==Leader { self.inspector(&mut c, x, l, extra); }
        } else {
            let rows=self.visible();
            let start=self.scroll(h,&rows);
            for (i,key) in rows.iter().copied().skip(start).enumerate() {
                let value=match key {
                    DirectKeys=>if self.direct {"on"} else {"off"},
                    ConfigFile=>"prefix",
                    _ if key.control() && key==self.selected=>self.controls.editing.as_deref().unwrap_or_else(||self.controls.value(key)),
                    _ if key.control()=>self.controls.value(key),
                    Restore=>self.program.as_str(),
                    Grids=>l.tr("Grid Editor","Редактор сеток"),
                    _=>self.draft.label(key,l),
                };
                row(i as u16,key.descriptor().label(l),value,key==self.selected);
            }
        }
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
        if self.filter.is_some() && self.visible().is_empty(){
            c.text(x+1,9,l.tr("No matches","Нет совпадений"),DIM,PANEL,false);return;
        }
        if self.selected==ConfigFile {c.text(x+1,7,&self.controls.config,DIM,PANEL,false);}
        let item=self.selected.descriptor();
        let source=match origin {
            "" | "L1" | "default" if self.selected==Leader && w>=100 => l.tr(
                "default · ~/.config/vibemux/vibemux.conf does not set it",
                "по умолчанию · ~/.config/vibemux/vibemux.conf не задаёт"),
            "default" if self.selected==ConfigFile=> l.tr("default · does not set it","по умолчанию · не задаёт"),
            "" | "L1" | "default" => l.tr("default","по умолчанию"),
            "runtime"=>l.tr("runtime","во время работы"),
            other=>other,
        };
        let name=item.tmux_option.map_or_else(||item.key.to_string(),|k|format!("tmux: {k} {}",item.scope));
        c.fill(Rect::new(0,h-3,w,1),BAR);
        c.text(2,h-3,&format!("{name} · {source}"),DIM,BAR,false);
        c.fill(Rect::new(0, h - 2, w, 1), BAR);
        c.text(2,h-2, item.explanation(l),TXT,BAR,false);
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
