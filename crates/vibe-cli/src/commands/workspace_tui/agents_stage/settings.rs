#![deny(unsafe_code)]
use super::pane::Appearance;
use ratatui_crossterm::crossterm::event::KeyCode as K;
use serde::{Deserialize, Serialize};
use vibe_agents::{Tier1Agent, daemon::admission::Limit};
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    pub teams_mode: usize,
    #[serde(skip)]
    pub notifications: bool,
    #[serde(skip)]
    pub outside_set: usize,
    pub grants: std::collections::BTreeSet<String>,
    pub settle: std::collections::BTreeMap<String, u64>,
    pub threshold: usize,
    pub ring: usize,
    pub policy: usize,
    pub click: usize,
    pub load_link_preview: bool,
    pub shell: String,
    pub args: String,
    #[serde(skip)]
    pub terminal: super::terminal_options::Options,
    pub windows: String,
    pub powershell: String,
    pub history: bool,
    pub bell: bool,
    pub wrap: bool,
    pub scrollback: usize,
    pub speed: f64,
    pub appearance: Appearance,
    pub copy_on_select: bool,
    pub trim: bool,
    pub right: bool,
    pub middle: bool,
    pub follow: bool,
    pub separators: String,
    pub unc_hosts: String,
    pub ssh_hosts: Vec<String>,
    pub launch_host: String,
    pub guard: bool,
    pub sleep: usize,
    pub sleep_minutes: usize,
    pub awake: usize,
    pub screen: bool,
    pub limit: usize,
    #[serde(skip)]
    pub effective: Option<Limit>,
    pub launch: Vec<(String, bool)>,
}
const HAS_MIDDLE: bool = cfg!(any(target_os = "linux", target_os = "macos"));
impl Default for Settings {
    fn default() -> Self {
        Self {
            teams_mode: 0,
            notifications: true,
            outside_set: 0,
            grants: Default::default(),
            settle: Default::default(),
            threshold: 32768,
            ring: 50,
            policy: 0,
            click: 0,
            load_link_preview: true,
            shell: String::new(),
            args: if cfg!(windows) {
                String::new()
            } else {
                "-l".into()
            },
            terminal: super::terminal_options::Options::initial(),
            windows: "powershell.exe".into(),
            powershell: "auto".into(),
            history: true,
            bell: false,
            wrap: true,
            scrollback: 10000,
            speed: 1.15,
            appearance: Default::default(),
            copy_on_select: false,
            trim: true,
            right: cfg!(windows),
            middle: HAS_MIDDLE,
            follow: false,
            separators: " ()[]{}',\"`".into(),
            unc_hosts: String::new(),
            ssh_hosts: vec![],
            launch_host: String::new(),
            guard: true,
            sleep: 0,
            sleep_minutes: 30,
            awake: 0,
            screen: false,
            limit: 256,
            effective: None,
            launch: Tier1Agent::ALL
                .iter()
                .map(|a| (a.slug().into(), true))
                .chain([("shell".into(), true)])
                .collect(),
        }
    }
}
impl Settings {
    pub const TEAMS: [&'static str; 3] = ["off", "in-process", "native-panes-shim"];
    pub const OUTSIDE: [&'static str; 3] = ["failures", "never", "always"];
    pub fn history_capacity(&self) -> usize {
        self.scrollback
    }
    pub fn normalize(&mut self) {
        let mut seen = std::collections::BTreeSet::new();
        self.launch.retain_mut(|(name, on)| {
            if name == "shell" {
                *on = true
            }
            !name.is_empty() && name.len() <= 80 && seen.len() < 128 && seen.insert(name.clone())
        });
        for row in Self::default().launch {
            if seen.insert(row.0.clone()) {
                self.launch.push(row)
            }
        }
        self.awake = self.awake.min(2);
        self.limit = self.limit.clamp(1, 4096);
        self.scrollback = self.scrollback.clamp(1, 100_000);
        self.appearance.cursor = self.appearance.cursor.clamp(1, 6);
    }
    pub fn providers(&self) -> Vec<usize> {
        self.launch
            .iter()
            .filter(|(_, on)| *on)
            .filter_map(|(id, _)| Tier1Agent::ALL.iter().position(|a| a.slug() == id))
            .collect()
    }
    pub fn limit(&self) -> Limit {
        if let Some(mut l) = self.effective {
            if l.editable {
                l.count = self.limit;
            }
            return l;
        }
        let mut l = Limit::environment().unwrap_or(Limit {
            count: 256,
            source: "default",
            editable: true,
        });
        if l.editable {
            l.count = self.limit
        }
        l
    }
}
#[derive(Default)]
pub struct Page {
    pub tab: usize,
    pub row: usize,
    pub(super) confirm_reset: bool,
    pub(super) edit: Option<String>,
    pub resume: Vec<String>,
}
const TABS: [&str; 6] = ["Терминал", "Сон", "Питание", "Лимиты", "Запуск", "Доставка"];
impl Page {
    pub fn title(&self) -> String {
        format!(
            "0 Настройки ▸ Агенты ▸ {}   Tab →   Enter · Esc",
            TABS[self.tab]
        )
    }
    pub fn rows(&self, s: &Settings) -> Vec<String> {
        let on = |b| if b { "да" } else { "нет" };
        let a = &s.appearance;
        let mut rows = match self.tab {
            0 => vec![
                if matches!(s.shell.as_str(), "" | "default") {
                    format!(
                        "Оболочка: по умолчанию ({})",
                        if cfg!(windows) { "cmd" } else { "sh" }
                    )
                } else {
                    format!("Оболочка: {}", s.shell)
                },
                format!("Прокрутка: {} · 5k / 10k / 25k / 50k / своё", s.scrollback),
                format!(
                    "Скорость прокрутки: {} ({})",
                    match s.speed {
                        v if v < 1.15 => "медленная",
                        1.15 => "обычная",
                        _ => "быстрая",
                    },
                    s.speed
                ),
                format!(
                    "Курсор по умолчанию: {}",
                    match a.cursor {
                        1 | 2 => "блок",
                        3 | 4 => "подчёркивание",
                        _ => "черта",
                    }
                ),
                format!("Мигание курсора: {}", on(a.blink)),
                format!("Приглушать окна вне фокуса: {}", on(a.inactive_dim)),
                format!(
                    "Жирный — ярким цветом: {}",
                    a.bright.map_or("как в терминале", on)
                ),
                format!("Копировать при выделении: {}", on(s.copy_on_select)),
                format!("Убирать общий отступ: {}", on(s.trim)),
                format!("Правая кнопка вставляет: {}", on(s.right)),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                format!("Средняя кнопка вставляет: {}", on(s.middle)),
                format!("Фокус за мышью: {}", on(s.follow)),
                format!(
                    "Открывать ссылки: {}",
                    if s.click == 1 {
                        "щелчок"
                    } else {
                        "Ctrl+щелчок"
                    }
                ),
                format!(
                    "Спрашивать перед остановкой оболочки с работающей командой: {}",
                    on(s.guard)
                ),
                #[cfg(windows)]
                format!("Оболочка Windows: {}", s.windows),
                #[cfg(windows)]
                format!("Версия PowerShell: {}", s.powershell),
            ],
            1 => vec![],
            2 if cfg!(windows) => vec![],
            2 => vec![
                format!(
                    "Не давать компьютеру уснуть: {}",
                    ["нет", "пока агенты работают", "всегда"][s.awake]
                ),
                format!("Не гасить экран: {}", on(s.screen)),
            ],
            3 => {
                let l = s.limit();
                vec![format!(
                    "Предел терминалов: {} · {}",
                    l.count,
                    if l.editable { "Enter" } else { l.source }
                )]
            }
            5 => vec![
                format!("Передать файлом от: {} КБ", s.threshold / 1024),
                format!("Карман: {} записей", s.ring),
                format!(
                    "Запись в буфер от программ в окнах: {}",
                    ["спрашивать", "разрешать", "запрещать"][s.policy.min(2)]
                ),
                format!(
                    "Щелчок по ссылке в Пульте: {}",
                    ["меню действий", "открыть", "ничего"][s.click.min(2)]
                ),
                format!("Загружать описание ссылки: {}", on(s.load_link_preview)),
                if self.confirm_reset {
                    format!(
                        "Сбросить разрешения буфера обмена для всех провайдеров ({})? · Enter — сбросить · Esc — отмена",
                        s.grants.len()
                    )
                } else {
                    format!(
                        "Разрешения на запись в буфер: {} · Enter — сбросить",
                        s.grants.len()
                    )
                },
            ],
            _ => s
                .launch
                .iter()
                .map(|(id, show)| {
                    if id == "shell" {
                        "Оболочка · закреплено".into()
                    } else {
                        format!("{} {id} · ← →", if *show { "●" } else { "○" })
                    }
                })
                .collect(),
        };
        if let Some(text) = &self.edit {
            rows[self.row] = format!("{text}▏")
        }
        rows
    }
    pub fn localized(&self, s: &Settings, ru: bool) -> (String, Vec<String>) {
        let mut rows = self.rows(s);
        if self.tab == 3
            && self.edit.is_none()
            && let Some(msg) = s.limit().notice(ru)
        {
            rows[0].push_str(&format!(" · {msg}"));
        }
        if ru {
            return (self.title(), rows);
        }
        let title = format!(
            "0 Settings ▸ Agents ▸ {}   Tab →   Enter · Esc",
            ["Terminal", "Sleep", "Power", "Limits", "Launch", "Delivery"][self.tab]
        );
        if self.tab == 5 {
            return (
                title,
                vec![
                    format!("Send as file above: {} KB", s.threshold / 1024),
                    format!("Pocket: {} items", s.ring),
                    format!(
                        "Clipboard writes from programs: {}",
                        ["ask", "allow", "deny"][s.policy.min(2)]
                    ),
                    format!(
                        "Link clicks in Desk: {}",
                        ["menu", "open", "none"][s.click.min(2)]
                    ),
                    format!(
                        "Load link preview: {}",
                        if s.load_link_preview { "on" } else { "off" }
                    ),
                    if self.confirm_reset {
                        format!(
                            "Reset clipboard permissions for all providers ({})? · Enter — reset · Esc — cancel",
                            s.grants.len()
                        )
                    } else {
                        format!(
                            "Clipboard write permissions: {} · Enter reset",
                            s.grants.len()
                        )
                    },
                ],
            );
        }
        let labels: &[&str] = match self.tab {
            0 => &[
                "Shell",
                "Scrollback",
                "Scroll speed",
                "Default cursor",
                "Blink cursor",
                "Dim inactive panes",
                "Bold as bright",
                "Copy on select",
                "Trim common gutter",
                "Right click pastes",
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                "Middle click pastes",
                "Focus follows mouse",
                "Open links",
                "Confirm before stopping a busy shell",
                "Windows shell",
                "PowerShell version",
            ],
            1 => &["Hibernate completed agents", "", "Resume supported by"],
            2 => &["Prevent sleep", "Keep display on"],
            3 => &["Terminal limit"],
            _ => &[],
        };
        let lines = rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                if self.edit.is_some() && self.row == i {
                    return r;
                }
                if self.tab == 1 && i == 1 {
                    return "← → off · 30 min · 1 h · 4 h · Enter custom".into();
                }
                if self.tab == 4 {
                    return r.replace("Оболочка · закреплено", "Shell · pinned");
                }
                let val = r.split_once(": ").map_or("", |(_, v)| v);
                if self.tab == 0 && i == 0 && matches!(s.shell.as_str(), "" | "default") {
                    return format!(
                        "Shell: default ({})",
                        if cfg!(windows) { "cmd" } else { "sh" }
                    );
                }
                if self.tab == 0 && i == 2 {
                    return format!(
                        "Scroll speed: {} ({})",
                        match s.speed {
                            v if v < 1.15 => "slow",
                            1.15 => "normal",
                            _ => "fast",
                        },
                        s.speed
                    );
                }
                let translated = match val {
                    "да" => "yes",
                    "нет" => "no",
                    "как в терминале" => "terminal default",
                    "блок" => "block",
                    "черта" => "bar",
                    "подчёркивание" => "underline",
                    "щелчок" => "click",
                    "Ctrl+щелчок" => "Ctrl+click",
                    "всегда" => "always",
                    "пока агенты работают" => "while agents work",
                    v => v,
                };
                format!(
                    "{}: {}",
                    labels[i],
                    translated
                        .replace("своё", "custom")
                        .replace("через ", "after ")
                        .replace(" мин", " min")
                        .replace(" ч", " h")
                )
            })
            .collect();
        (title, lines)
    }
    pub fn key(&mut self, k: K, s: &mut Settings) -> bool {
        if self.confirm_reset {
            match k {
                K::Enter => {
                    s.grants.clear();
                    self.confirm_reset = false;
                }
                K::Esc => self.confirm_reset = false,
                _ => (),
            }
            return true;
        }
        if let Some(text) = &mut self.edit {
            match k {
                K::Esc => self.edit = None,
                K::Char(c) if text.len() < 4096 => text.push(c),
                K::Backspace => {
                    text.pop();
                }
                K::Enter => {
                    let num = text.parse::<usize>().ok();
                    match (self.tab, self.row) {
                        (0, 0) => s.shell = text.clone(),
                        (0, 13) => s.windows = text.clone(),
                        (0, 14) => s.powershell = text.clone(),
                        (0, 1) => s.scrollback = num.unwrap_or(s.scrollback).clamp(1, 100000),
                        (3, 0) if s.limit().editable => {
                            s.limit = num.unwrap_or(s.limit).clamp(1, 4096)
                        }
                        _ => (),
                    }
                    self.edit = None
                }
                _ => (),
            }
            return true;
        }
        let next = |list: &[usize], n| {
            let i = list.iter().position(|x| *x == n).unwrap_or(0);
            list[(i + if k == K::Left { list.len() - 1 } else { 1 }) % list.len()]
        };
        match k {
            K::Esc => return false,
            K::Tab | K::BackTab => {
                self.row = 0;
                loop {
                    self.tab = (self.tab + if k == K::Tab { 1 } else { 5 }) % 6;
                    if self.tab != 1 && !(cfg!(windows) && self.tab == 2) {
                        break;
                    }
                }
            }
            K::Up => self.row = self.row.saturating_sub(1),
            K::Down => self.row = (self.row + 1).min(self.rows(s).len().saturating_sub(1)),
            K::Enter | K::Left | K::Right => match (self.tab, self.row) {
                (0, 0) => self.edit = Some(s.shell.clone()),
                (0, 1) if k == K::Enter => self.edit = Some(String::new()),
                (0, 1) => s.scrollback = next(&[5000, 10000, 25000, 50000], s.scrollback),
                (0, 2) => s.cycle_speed(k == K::Left),
                (0, 3) => {
                    s.appearance.cursor = next(&[2, 6, 4], s.appearance.cursor as usize) as u16
                }
                (0, 4) => s.appearance.blink = !s.appearance.blink,
                (0, 5) => s.appearance.inactive_dim = !s.appearance.inactive_dim,
                (0, 6) => {
                    s.appearance.bright = match s.appearance.bright {
                        None => Some(true),
                        Some(true) => Some(false),
                        _ => None,
                    }
                }
                (0, 7) => s.copy_on_select = !s.copy_on_select,
                (0, 8) => s.trim = !s.trim,
                (0, 9) => s.right = !s.right,
                (0, 10) if HAS_MIDDLE => s.middle = !s.middle,
                (0, i) if i == 10 + usize::from(HAS_MIDDLE) => s.follow = !s.follow,
                (0, i) if i == 11 + usize::from(HAS_MIDDLE) => s.click = usize::from(s.click != 1),
                (0, i) if i == 12 + usize::from(HAS_MIDDLE) => s.guard = !s.guard,
                (0, 13) => self.edit = Some(s.windows.clone()),
                (0, 14) => self.edit = Some(s.powershell.clone()),
                (2, 0) => s.awake = next(&[0, 1, 2], s.awake),
                (2, 1) => s.screen = !s.screen,
                (3, 0) if s.limit().editable => self.edit = Some(String::new()),
                (5, 0) => s.threshold = next(&[8192, 16384, 32768, 65536], s.threshold),
                (5, 1) => s.ring = next(&[10, 25, 50, 100], s.ring),
                (5, 2) => s.policy = next(&[0, 1, 2], s.policy),
                (5, 3) => s.click = next(&[0, 1, 2], s.click),
                (5, 4) => s.load_link_preview = !s.load_link_preview,
                (5, 5) if k == K::Enter => self.confirm_reset = !s.grants.is_empty(),
                (4, i) => {
                    if k == K::Enter {
                        if s.launch[i].0 != "shell" {
                            s.launch[i].1 = !s.launch[i].1
                        }
                    } else {
                        let j = if k == K::Left {
                            i.saturating_sub(1)
                        } else {
                            (i + 1).min(s.launch.len() - 1)
                        };
                        s.launch.swap(i, j);
                        self.row = j
                    }
                }
                _ => (),
            },
            _ => (),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivery_settings_copy_desk_and_link_preview_toggle() {
        let mut s = Settings::default();
        assert!(s.load_link_preview);
        s.grants.insert("claude".into());
        s.grants.insert("codex".into());
        let mut page = Page {
            tab: 5,
            ..Default::default()
        };
        let (_, ru_rows) = page.localized(&s, true);
        assert_eq!(ru_rows[1], "Карман: 50 записей");
        assert_eq!(ru_rows[3], "Щелчок по ссылке в Пульте: меню действий");
        assert_eq!(ru_rows[4], "Загружать описание ссылки: да");
        assert_eq!(
            ru_rows[5],
            "Разрешения на запись в буфер: 2 · Enter — сбросить"
        );

        let (_, en_rows) = page.localized(&s, false);
        assert_eq!(en_rows[1], "Pocket: 50 items");
        assert_eq!(en_rows[3], "Link clicks in Desk: menu");
        assert_eq!(en_rows[4], "Load link preview: on");
        assert_eq!(en_rows[5], "Clipboard write permissions: 2 · Enter reset");

        page.row = 4;
        assert!(page.key(K::Enter, &mut s));
        assert!(!s.load_link_preview);
        assert_eq!(
            page.localized(&s, true).1[4],
            "Загружать описание ссылки: нет"
        );
        assert_eq!(page.localized(&s, false).1[4], "Load link preview: off");

        page.row = 5;
        assert!(page.key(K::Enter, &mut s));
        assert_eq!(s.grants.len(), 2);
        assert_eq!(
            page.localized(&s, true).1[5],
            "Сбросить разрешения буфера обмена для всех провайдеров (2)? · Enter — сбросить · Esc — отмена"
        );
        assert_eq!(
            page.localized(&s, false).1[5],
            "Reset clipboard permissions for all providers (2)? · Enter — reset · Esc — cancel"
        );
        for k in [K::Left, K::Right, K::Esc, K::Left, K::Right] {
            assert!(page.key(k, &mut s));
        }
        assert!(!page.confirm_reset);
        assert_eq!(s.grants.len(), 2);
        assert!(page.key(K::Enter, &mut s));
        assert!(page.key(K::Enter, &mut s));
        assert!(s.grants.is_empty());
        assert!(page.key(K::Enter, &mut s));
        assert!(!page.confirm_reset);
        assert_eq!(
            page.localized(&s, true).1[5],
            "Разрешения на запись в буфер: 0 · Enter — сбросить"
        );
    }
}
