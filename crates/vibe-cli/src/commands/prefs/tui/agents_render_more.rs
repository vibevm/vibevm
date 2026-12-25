#![deny(unsafe_code)]
use super::{
    agents_pages_state::Value,
    agents_render::{control, show},
    state::PrefsApp,
};
use crate::commands::tree::tui::theme::{Role, Theme};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style, text::Line};

struct Page<'a> {
    b: &'a mut Buffer,
    r: Rect,
    t: &'a Theme,
    small: bool,
}
impl Page<'_> {
    fn at_words(&mut self, x: u16, y: u16, text: &str, style: Style) {
        let max = usize::from(self.r.width.saturating_sub(x + 5));
        self.at(x, y, clip_words(text, max, self.t.tier()), style);
    }
    fn at(&mut self, x: u16, y: u16, text: impl Into<String>, style: Style) {
        let dx = x + 2;
        if dx >= self.r.width || y >= self.r.height {
            return;
        }
        let r = Rect {
            x: self.r.x + dx,
            width: self.r.width - dx,
            ..self.r
        };
        show(self.b, r, y, Line::styled(text.into(), style), self.t);
    }
    fn section(&mut self, y: u16, title: &str) {
        self.at(0, y, title, self.t.role_fg_bold(Role::Iris));
        let n = title.chars().count() as u16 + 1;
        self.at(
            n,
            y,
            super::agents_render::rule(self.r.width.saturating_sub(n + 6) as usize),
            self.t.border(),
        );
    }
    fn raise(&mut self, y: u16, stripe: bool) {
        let pad = if stripe { 0 } else { 2 };
        if y >= self.r.height {
            return;
        }
        self.b.set_style(
            Rect::new(
                self.r.x + pad,
                self.r.y + y,
                self.r.width.saturating_sub(pad * 2),
                1,
            ),
            self.t.surface_raised(),
        );
        if stripe {
            super::agents_render::stripe(self.b, self.r, y, self.t);
        }
    }
    fn limits(&mut self, a: &PrefsApp) {
        let (t, l) = (self.t, a.lang);
        let sub = t.role_fg(Role::Subtext);
        let bold = t.role_fg_bold(Role::Text);
        let limit = a.agents.draft.limit();
        let n = limit.count;
        let top = if self.small { 0 } else { 3 };
        self.section(top, l.tr("TERMINALS", "ТЕРМИНАЛЫ"));
        self.raise(top + 1, true);
        self.at(
            0,
            top + 1,
            l.tr("Terminal limit", "Предел терминалов"),
            bold,
        );
        let vx = if self.small { 20 } else { 40 };
        let value = a
            .agents
            .edit
            .as_ref()
            .map_or_else(|| n.to_string(), |s| format!("{s}_"));
        if limit.editable {
            self.at(vx, top + 1, "<", t.dim());
            self.at(vx + value.chars().count() as u16 + 5, top + 1, ">", t.dim());
        }
        self.at(
            vx + 2,
            top + 1,
            format!(" {value} "),
            t.surface_band().patch(bold),
        );
        const ENV: &str = "VIBE_AGENTS_MAX_TERMINALS";
        self.at(
            2,
            top + 2,
            if limit.editable {
                l.tr(
                    "16 to 1024 · windows over the limit will not open",
                    "от 16 до 1024 · новые окна сверх предела не откроются",
                )
                .into()
            } else {
                format!("{ENV} · {}", l.tr("read only", "только для чтения"))
            },
            t.dim(),
        );
        self.at(0, top + 4, l.tr("In use", "Сейчас занято"), sub);
        if let Some([agents, terms, auto]) = a.agents.usage {
            let used = agents + terms + auto;
            let width = if self.small { 18 } else { 28 };
            let fill = (used * width / n.max(1)).min(width);
            let (full, empty) = super::agents_render::meter(fill, width);
            self.at(vx, top + 4, full, t.role_fg(Role::Foam));
            self.at(vx + fill as u16, top + 4, empty, t.border());
            self.at(
                vx + width as u16 + 2,
                top + 4,
                format!("{used} {} {n}", l.tr("of", "из")),
                bold,
            );
            self.at(
                2,
                top + 5,
                format!(
                    "{} {agents} · {} {terms} · {} {auto}",
                    l.tr("agents", "агенты"),
                    l.tr("terminals", "терминалы"),
                    l.tr("automation", "автоматика")
                ),
                t.dim(),
            );
        } else {
            self.at(vx, top + 4, "—", t.dim())
        }
        let y = top + if self.small { 6 } else { 7 };
        self.section(y, l.tr("AT THE LIMIT", "ЧТО БУДЕТ НА ПРЕДЕЛЕ"));
        for i in 1..=4 {
            self.raise(y + i, false)
        }
        self.at(2, y + 1, "⊘", t.role_fg_bold(Role::Love));
        self.at(
            4,
            y + 1,
            format!(
                "{} {n} {} {n} {}.",
                l.tr("Cannot start:", "Нельзя запустить: занято"),
                l.tr("of", "из"),
                l.tr("terminals in use", "терминалов")
            ),
            t.text(),
        );
        self.at(
            4,
            y + 2,
            l.tr(
                "Limit — 0 Settings ▸ Agents ▸ Limits",
                "Предел — 0 Настройки ▸ Агенты ▸ Лимиты",
            ),
            t.dim(),
        );
        self.at(2, y + 3, "⏳", t.role_fg_bold(Role::Gold));
        self.at(
            4,
            y + 3,
            if self.small {
                l.tr(
                    "Automation waits in the queue.",
                    "Автоматика ждёт: «в очереди · предел автоматики».",
                )
            } else {
                l.tr(
                    "Automation waits on its card: “queued · automation limit”.",
                    "Запуск автоматики ждёт на карточке: «в очереди · предел автоматики».",
                )
            },
            sub,
        );
        let y = y + if self.small { 5 } else { 6 };
        self.section(y, l.tr("SOURCE", "ИСТОЧНИК"));
        if limit.editable {
            self.at(
                0,
                y + 1,
                l.tr(
                    "Value from settings (L1).",
                    "Значение берётся из настроек (L1).",
                ),
                sub,
            );
            let intro = l.tr("If you set ", "Если задана переменная ");
            self.at(0, y + 2, intro, t.dim());
            self.at(
                intro.chars().count() as u16,
                y + 2,
                ENV,
                t.role_fg(Role::Gold),
            );
            self.at(
                (intro.chars().count() + ENV.len()) as u16,
                y + 2,
                ",",
                t.dim(),
            );
            self.at(
                0,
                y + 3,
                l.tr(
                    "the row becomes read-only and shows that source.",
                    "строка станет только для чтения и покажет этот источник.",
                ),
                t.dim(),
            );
        } else {
            self.at(0, y + 1, ENV, t.role_fg(Role::Gold));
        }
    }
    fn power(&mut self, a: &PrefsApp) {
        let (t, l, s) = (self.t, a.lang, &a.agents.draft);
        let sub = t.role_fg(Role::Subtext);
        let bold = t.role_fg_bold(Role::Text);
        let top = if self.small { 0 } else { 3 };
        let screen = a.agents.selected[6] == 1;
        self.section(top, l.tr("SLEEP", "СОН"));
        self.at(
            0,
            top + 1,
            l.tr("Prevent computer sleep", "Не давать компьютеру уснуть"),
            bold,
        );
        let opts = [
            (
                l.tr("no", "нет"),
                l.tr(
                    "normal sleep; agents pause with the system",
                    "система засыпает как обычно; агенты встанут на паузу вместе с ней",
                ),
            ),
            (
                l.tr("while agents work", "пока агенты работают"),
                l.tr(
                    "sleep resumes once the last agent waits for you or finishes",
                    "сон разрешён снова, когда последний агент ждёт вас или закончил",
                ),
            ),
            (
                l.tr("always", "всегда"),
                l.tr("while vibevm is open", "пока открыт vibevm"),
            ),
        ];
        for (i, (name, desc)) in opts.into_iter().enumerate() {
            let y = top + 2 + i as u16 * 2;
            let on = s.awake == i;
            if on && !screen {
                self.raise(y, true);
                self.raise(y + 1, true)
            }
            self.at(
                2,
                y,
                format!("{} {name}", if on { "●" } else { "○" }),
                if on { bold } else { sub },
            );
            self.at(
                6,
                y + 1,
                if self.small && i < 2 {
                    if i == 0 {
                        l.tr(
                            "agents pause with the system",
                            "агенты засыпают вместе с системой",
                        )
                    } else {
                        l.tr(
                            "until agents finish or wait",
                            "пока агенты не закончат или не будут ждать",
                        )
                    }
                } else {
                    desc
                },
                t.dim(),
            );
        }
        let y = top + if self.small { 8 } else { 9 };
        self.section(y, l.tr("DISPLAY", "ЭКРАН"));
        if screen {
            self.raise(y + 1, true)
        }
        self.at(
            0,
            y + 1,
            l.tr("Keep display on", "Не гасить экран"),
            if screen { bold } else { t.text() },
        );
        let dx = if self.small { 24 } else { 42 };
        if self.r.width > dx {
            show(
                self.b,
                Rect {
                    x: self.r.x + dx,
                    width: self.r.width - dx,
                    ..self.r
                },
                y + 1,
                control(Value::Toggle(s.screen), a, screen),
                t,
            );
        }
        self.at(
            2,
            y + 2,
            l.tr(
                "only while the rule above keeps the computer awake",
                "действует, только пока компьютер не спит по правилу выше",
            ),
            t.dim(),
        );
        let y = y + if self.small { 3 } else { 4 };
        self.section(y, l.tr("NOW", "СЕЙЧАС"));
        if let Some(names) = &a.agents.awake_by {
            self.at(
                0,
                y + 1,
                l.tr("☾ awake", "☾ не спит"),
                t.role_fg_bold(Role::Foam),
            );
            self.at(
                11,
                y + 1,
                format!(
                    "· {} {names} {}",
                    l.tr("held by", "держат"),
                    l.tr("— working", "— они работают")
                ),
                sub,
            );
            self.at(
                2,
                y + 2,
                l.tr(
                    "the status bar shows “☾ awake” while sleep is blocked",
                    "в строке состояния видно «☾ не спит», пока сон удерживается",
                ),
                t.dim(),
            );
        } else {
            self.at(0, y + 1, "—", sub)
        }
        if !self.small {
            self.at(
                0,
                y + 4,
                l.tr(
                    "Team power policy is coming later; for now you decide.",
                    "Командная политика питания появится позже; сейчас решение только ваше.",
                ),
                t.dim(),
            );
        }
    }
    fn hosts(&mut self, a: &PrefsApp) {
        let (t, l, h) = (self.t, a.lang, &a.agents);
        let sub = t.role_fg(Role::Subtext);
        let bold = t.role_fg_bold(Role::Text);
        let y = if self.small { 0 } else { 3 };
        let (kind, status, count) = if self.small {
            (18, 26, 47)
        } else {
            (20, 31, 52)
        };
        self.b.set_style(
            Rect::new(
                self.r.x + 2,
                self.r.y + y,
                self.r.width.saturating_sub(4),
                1,
            ),
            t.surface_band(),
        );
        for (x, label) in [
            (1, l.tr("Host", "Хост")),
            (kind, l.tr("Kind", "Вид")),
            (status, l.tr("Status", "Состояние")),
            (count, l.tr("Agents", "Агентов")),
            (62, l.tr("Project", "Проект")),
        ] {
            self.at(x, y, label, t.dim());
        }
        if h.hosts.is_empty() {
            self.raise(y + 1, true);
            self.at(1, y + 1, l.tr("◉ here", "◉ здесь"), bold);
            self.at(kind, y + 1, l.tr("this PC", "этот ПК"), sub);
            self.at(
                status,
                y + 1,
                l.tr("● online", "● на связи"),
                t.role_fg(Role::Success),
            );
            self.at(
                0,
                y + 3,
                l.tr("Enter — local shells", "Enter — локальные оболочки"),
                sub,
            );
            return;
        }
        for (i, host) in h.hosts.iter().enumerate() {
            let y = y + 1 + i as u16;
            if h.host_index == i {
                self.raise(y, true)
            }
            self.at(1, y, host.icon, t.role_fg(Role::Iris));
            self.at(3, y, host.name, bold);
            self.at(kind, y, host.kind, sub);
            self.at(
                status,
                y,
                host.status,
                t.role_fg(match host.status.chars().next() {
                    Some('●') => Role::Success,
                    Some('○') => Role::Muted,
                    _ => Role::Love,
                }),
            );
            self.at(count, y, host.count, t.text());
            self.at(62, y, host.path, sub);
        }
        if !self.small {
            self.at(
                1,
                y + 6,
                l.tr(
                    "* last known: the agent on gpu-box may have kept working offline",
                    "* последнее известное: агент на gpu-box мог продолжить работу без связи",
                ),
                t.dim(),
            );
        }
        let host = &h.hosts[h.host_index];
        let y = y + if self.small { 6 } else { 8 };
        self.section(y, &host.name.to_uppercase());
        let project = format!(
            "{} · {}",
            host.path,
            l.tr("same branches as here", "ветки как здесь")
        );
        let key = if host.trusted && host.public_key.is_some() {
            l.tr("trusted", "доверен")
        } else {
            host.key
        };
        for (i, (label, value)) in [
            (l.tr("Address", "Адрес"), host.address),
            (l.tr("Host key", "Ключ хоста"), key),
            (l.tr("Project", "Проект"), &project),
            (
                l.tr("Agents", "Агенты"),
                l.tr(
                    "claude, codex · vibe installs on first start",
                    "claude, codex · ставит vibe при первом запуске",
                ),
            ),
            (
                l.tr("Disconnect", "Обрыв связи"),
                l.tr(
                    "agents continue; Console shows last known state",
                    "агенты продолжают; Пульт покажет «последнее известное»",
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.at(0, y + 1 + i as u16, label, sub);
            self.at_words(16, y + 1 + i as u16, value, t.text());
        }
        let y = y + if self.small { 6 } else { 7 };
        let band = t.surface_band();
        self.at(
            0,
            y,
            l.tr("Launch new agents on", "Запускать новых агентов"),
            sub,
        );
        self.at(26, y, l.tr(" here ▾ ", " здесь ▾ "), band);
        let y = y + if self.small { 1 } else { 2 };
        self.at(
            0,
            y,
            l.tr(" + Add host… ", " + Добавить хост… "),
            band.patch(bold),
        );
        self.at(
            21,
            y,
            l.tr(" P Test connection ", " П Проверить связь "),
            band,
        );
        self.at(43, y, l.tr("SSH · WSL · VM", "SSH · WSL · ВМ"), t.dim());
        if !self.small {
            self.at(0,y+2,l.tr("VM and WSL hosts start on demand; agents need only a terminal and git.","Хост ВМ или WSL запускается по требованию; агентам нужен только терминал и git."),t.dim());
        }
    }
}

pub(super) fn draw(a: &PrefsApp, page: usize, b: &mut Buffer, r: Rect) -> bool {
    let l = a.lang;
    let t = &a.theme;
    let desc = match page {
        5 => l.tr(
            "Protect your computer when agents or automation start many processes.",
            "Защита компьютера, когда агенты или автоматика запускают много процессов.",
        ),
        6 => l.tr(
            "Let the computer sleep while agents work? By default the system decides.",
            "Спать ли компьютеру, пока агенты работают. По умолчанию система решает сама.",
        ),
        8 if !a.agents.local_shells => l.tr(
            "Where agents run: this computer, SSH machines, WSL and virtual machines.",
            "Где запускаются агенты: этот компьютер, машины по SSH, WSL и виртуальные машины.",
        ),
        _ => return false,
    };
    let small = r.width < 82 || r.height < 26;
    let mut p = Page { b, r, t, small };
    let sub = t.role_fg(Role::Subtext);
    if !small {
        p.at(0, 1, desc, sub)
    }
    match page {
        5 => p.limits(a),
        6 => p.power(a),
        _ => {
            p.hosts(a);
            if let Some(contact) = &a.agents.host_confirm {
                super::agents_host_key::draw(a, contact, b, r);
                return true;
            }
        }
    }
    show(
        b,
        Rect {
            x: r.x + 2,
            width: r.width.saturating_sub(2),
            ..r
        },
        r.height.saturating_sub(1),
        super::agents_render::layer(a),
        t,
    );
    true
}

fn clip_words(text: &str, max: usize, tier: crate::commands::tree::tui::theme::Tier) -> String {
    use unicode_width::UnicodeWidthStr;
    if text.width() <= max {
        return text.to_owned();
    }
    let dots = if tier == crate::commands::tree::tui::theme::Tier::T0 {
        "..."
    } else {
        "…"
    };
    let budget = max.saturating_sub(dots.width());
    if budget == 0 {
        return String::new();
    }
    let mut cut = 0;
    let mut last_space = None;
    let mut cols = 0;
    for (idx, ch) in text.char_indices() {
        let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
        if cols + w > budget {
            break;
        }
        if ch.is_whitespace() {
            last_space = Some(idx);
        }
        cols += w;
        cut = idx + ch.len_utf8();
    }
    let end = last_space.filter(|&i| i > 0).unwrap_or(cut);
    let head = text[..end].trim_end_matches(|c: char| c.is_whitespace() || c == '·' || c == ',');
    format!("{head}{dots}")
}
