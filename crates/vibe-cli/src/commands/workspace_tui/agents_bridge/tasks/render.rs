#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{Role, Tier},
    ui::system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::{style::Style, text::Line};
use unicode_width::UnicodeWidthStr;
pub(super) struct Paint<'a> {
    pub(super) b: &'a mut Buffer,
    pub(super) t: &'a Theme,
    pub(super) l: UiLang,
}
pub(super) fn row(a: Rect, y: u16) -> Rect {
    Rect::new(a.x, a.y + y, a.width, 1).intersection(a)
}
fn groups(l: UiLang) -> [&'static str; 4] {
    [
        l.tr("UNASSIGNED", "БЕЗ ИСПОЛНИТЕЛЯ"),
        l.tr("WITH AGENTS", "У АГЕНТОВ"),
        l.tr("AWAITING REVIEW", "ЖДУТ ПРОВЕРКИ"),
        l.tr("CLOSED", "ЗАКРЫТЫЕ"),
    ]
}
const ROLES: [Role; 4] = [Role::Gold, Role::Foam, Role::Success, Role::Muted];
impl Paint<'_> {
    pub(super) fn put(&mut self, a: Rect, x: u16, y: u16, s: impl AsRef<str>, ink: Style) {
        if x >= a.width || y >= a.height {
            return;
        }
        let safe = display_text(s.as_ref(), self.t.tier() == Tier::T0, self.l);
        self.b
            .set_stringn(a.x + x, a.y + y, safe, (a.width - x) as usize, ink);
    }
    pub(super) fn rail(&mut self, a: Rect, v: &ViewState) {
        let (t, l) = (self.t, self.l);
        let source_filter = v.active_source();
        self.b.set_style(a, t.surface_band());
        for (y, label) in [
            (1, l.tr("SOURCES", "ИСТОЧНИКИ")),
            (7, l.tr("STATE", "СОСТОЯНИЕ")),
            (13, l.tr("LABELS", "МЕТКИ")),
            (16, l.tr("VIEW", "ВИД")),
        ] {
            self.put(a, 1, y, label, t.role_fg_bold(Role::Muted))
        }
        let mut sources = Vec::new();
        let mut labels = Vec::new();
        for r in &v.rows {
            let source = r.source.as_str();
            if !sources.contains(&source)
                && !v.offline.iter().any(|o| o.eq_ignore_ascii_case(source))
            {
                sources.push(source)
            }
            for label in r.labels.split_whitespace() {
                if !labels.contains(&label) {
                    labels.push(label)
                }
            }
        }
        let offline: Vec<_> = v
            .offline
            .iter()
            .filter(|s| {
                !forge::optional_tracker(s)
                    || v.rows.iter().any(|r| r.source.eq_ignore_ascii_case(s))
            })
            .collect();
        let online = sources.len().min(4 - offline.len().min(3));
        for (i, s) in offline.into_iter().take(4 - online).enumerate() {
            let y = 2 + (online + i) as u16;
            self.put(
                a,
                2,
                y,
                format!("○ {}", if s == "jira" { "Jira" } else { s }),
                t.dim(),
            );
            self.put(a, 12, y, l.tr("offline", "нет связи"), t.dim());
        }
        for (i, s) in sources.iter().take(online).enumerate() {
            self.put(a, 2, 2 + i as u16, "●", t.role_fg(Role::Success));
            self.put(
                a,
                4,
                2 + i as u16,
                s,
                if *s == v.active_source() {
                    t.role_fg_bold(Role::Iris)
                } else {
                    t.text()
                },
            );
            self.put(
                a,
                a.width - 3,
                2 + i as u16,
                format!("{:2}", v.rows.iter().filter(|r| r.source == *s).count()),
                t.dim(),
            )
        }
        for (i, label) in [
            l.tr("All open", "Все открытые"),
            l.tr("Unassigned", "Без исполнителя"),
            l.tr("With agents", "У агентов"),
            l.tr("Awaiting review", "Ждут проверки"),
        ]
        .iter()
        .enumerate()
        {
            let n = v
                .rows
                .iter()
                .filter(|r| {
                    v.matches(r, source_filter) && r.group() != 3 && (i == 0 || r.group() + 1 == i)
                })
                .count();
            let y = 8 + i as u16;
            if i == v.filter {
                self.b.set_style(row(a, y), t.surface_raised())
            }
            self.put(a, 2, y, label, t.text());
            self.put(a, a.width - 4, y, format!("{n:2}"), t.dim())
        }
        let mut x = 2;
        for label in labels.iter().take(3) {
            self.put(
                a,
                x,
                14,
                format!(" {label} "),
                t.section_badge(match *label {
                    "bug" => Role::Love,
                    "auth" => Role::Gold,
                    _ => Role::Foam,
                }),
            );
            x += label.width() as u16 + 3;
        }
        for (i, label) in [
            l.tr("List", "Список"),
            l.tr("Projects", "Проекты"),
            l.tr("Runs", "Прогоны"),
            l.tr("Graph", "Граф"),
        ]
        .iter()
        .enumerate()
        {
            self.put(
                a,
                2,
                17 + i as u16,
                format!("{} {label}", if i == v.mode { "●" } else { "○" }),
                if i == v.mode {
                    t.role_fg_bold(Role::Text)
                } else {
                    t.key_desc()
                },
            )
        }
    }
    pub(super) fn list(&mut self, a: Rect, v: &ViewState, rows: &[&Row]) {
        let (t, l) = (self.t, self.l);
        let source_filter = v.active_source();
        self.b.set_style(row(a, 1), t.surface_band());
        self.put(
            a,
            1,
            1,
            if v.search { ">" } else { "⌕" },
            t.role_fg(Role::Iris),
        );
        self.put(
            a,
            3,
            1,
            if v.query.is_empty() && !v.search {
                l.tr("Search tasks", "Поиск задач")
            } else {
                &v.query
            },
            t.role_fg_bold(Role::Text),
        );
        let mut y = 3;
        let mut prev = None;
        let page = (a.height.saturating_sub(6) / 4).max(1) as usize;
        let start = if v.cursor < page {
            0
        } else {
            v.cursor + 1 - page
        };
        for (i, r) in rows.iter().enumerate().skip(start) {
            let g = r.group();
            let role = ROLES[g];
            if prev != Some(g) {
                prev = Some(g);
                self.b.set_style(row(a, y), t.surface_band());
                self.put(a, 1, y, groups(l)[g], t.role_fg_bold(role));
                self.put(
                    a,
                    a.width - 4,
                    y,
                    format!(" {} ", rows.iter().filter(|r| r.group() == g).count()),
                    t.section_badge(role),
                );
                y += 1
            }
            for h in y..y + 2 {
                self.b.set_style(
                    row(a, h),
                    if v.cursor == i {
                        t.surface_raised()
                    } else {
                        t.surface_band()
                    },
                );
                self.put(a, 0, h, "▌", t.role_fg(role))
            }
            let id = format!("#{}", r.task.item);
            self.put(a, 2, y, &id, t.dim());
            self.put(
                a,
                3 + id.len() as u16,
                y,
                &r.task.title,
                t.role_fg_bold(Role::Text),
            );
            self.put(
                a,
                a.width.saturating_sub(1 + r.age.width() as u16),
                y,
                &r.age,
                t.dim(),
            );
            let note = r.task.note.as_deref().unwrap_or_else(|| r.status(l));
            self.put(
                a,
                2,
                y + 1,
                if r.labels.is_empty() { note } else { &r.labels },
                t.role_fg(if r.task.status == Status::WaitingForYou {
                    Role::Love
                } else {
                    role
                }),
            );
            y += 3;
            if y >= a.height {
                break;
            }
        }
        if !v.closed {
            self.put(
                a,
                1,
                y,
                format!(
                    "▸ {} {}",
                    l.tr("Closed", "Закрытые"),
                    v.rows
                        .iter()
                        .filter(|r| v.matches(r, source_filter) && r.group() == 3)
                        .count()
                ),
                t.dim(),
            )
        }
    }
    pub(super) fn graph(&mut self, a: Rect, v: &ViewState, rows: &[&Row]) {
        let (t, l) = (self.t, self.l);
        self.put(
            a,
            1,
            1,
            l.tr("Runs · dependency graph", "Прогоны · граф зависимостей"),
            t.role_fg_bold(Role::Iris),
        );
        let page = (a.height.saturating_sub(3) / 3).max(1) as usize;
        for (i, r) in rows
            .iter()
            .enumerate()
            .skip(v.cursor / page * page)
            .take(page)
        {
            let y = 3 + (i % page) as u16 * 3;
            if i == v.cursor {
                self.b.set_style(row(a, y), t.surface_raised())
            }
            self.put(
                a,
                1,
                y,
                format!("#{} {} · {}", r.task.item, r.task.title, r.source),
                t.role_fg_bold(Role::Text),
            );
            let suffix = if !r.gate.is_empty() {
                format!(" · {}: {}", l.tr("open gate", "открыто решение"), r.gate)
            } else if r.task.failed {
                format!(" · {}", l.tr("attempt failed", "попытка не удалась"))
            } else if let Some(dep) = r.suffix.strip_prefix("waiting on #") {
                format!(" · {}{dep}", l.tr("waiting on #", "ждёт №"))
            } else {
                String::new()
            };
            self.put(
                a,
                3,
                y + 1,
                format!("{}{}", r.status(l), suffix),
                t.role_fg(ROLES[r.group()]),
            );
            let edges = r
                .task
                .dependencies
                .iter()
                .map(|id| {
                    v.rows
                        .iter()
                        .find(|x| x.run == r.run && x.task.id == *id)
                        .map_or_else(|| id.clone(), |x| format!("#{}", x.task.item))
                })
                .collect::<Vec<_>>();
            if !edges.is_empty() {
                self.put(
                    a,
                    3,
                    y + 2,
                    format!("{} → #{}", edges.join(", "), r.task.item),
                    t.key_desc(),
                )
            }
        }
    }
    pub(super) fn grouped(&mut self, a: Rect, v: &ViewState, rows: &[&Row]) {
        let (t, l) = (self.t, self.l);
        self.put(
            a,
            0,
            0,
            if v.mode == 1 {
                l.tr("Projects", "Проекты")
            } else {
                l.tr("Runs", "Прогоны")
            },
            t.role_fg_bold(Role::Iris),
        );
        let mut previous = None;
        let mut y = 1;
        let capacity = usize::from(a.height.saturating_sub(1) / 2).max(1);
        for (i, r) in rows
            .iter()
            .enumerate()
            .skip(v.cursor.saturating_sub(capacity - 1))
        {
            let group = if v.mode == 1 { &r.source } else { &r.run };
            if previous != Some(group) {
                self.put(
                    a,
                    0,
                    y,
                    if group.is_empty() {
                        l.tr("Unassigned", "Без привязки")
                    } else {
                        group
                    },
                    t.role_fg_bold(Role::Foam),
                );
                previous = Some(group);
                y += 1;
            }
            if y >= a.height {
                break;
            }
            self.put(
                a,
                2,
                y,
                format!("#{} · {} · {}", r.task.item, r.status(l), r.task.title),
                if i == v.cursor {
                    t.row_selection()
                } else {
                    t.text()
                },
            );
            y += 1;
        }
    }
    pub(super) fn detail(&mut self, a: Rect, r: &Row, program: Option<Tier1Agent>) {
        let (t, l) = (self.t, self.l);
        let title = display_text(
            &format!(" #{} · {} ", r.task.item, r.source),
            t.tier() == Tier::T0,
            l,
        );
        let a = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::styled(title, t.key_desc()),
                right_title: None,
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            self.b,
        )
        .inner;
        self.put(a, 0, 1, &r.task.title, t.role_fg_bold(Role::Text));
        let mut x = 0;
        for tag in r.labels.split_whitespace() {
            self.put(
                a,
                x,
                2,
                format!(" {tag} "),
                t.section_badge(if tag == "bug" { Role::Love } else { Role::Foam }),
            );
            x += tag.width() as u16 + 3;
        }
        self.put(
            a,
            x,
            2,
            if r.age.is_empty() {
                r.status(l)
            } else {
                &r.age
            },
            t.dim(),
        );
        for (i, s) in r.task.brief.lines().take(5).enumerate() {
            self.put(a, 0, 4 + i as u16, s, t.key_desc())
        }
        self.put(
            a,
            0,
            9,
            format!("{}   {}", l.tr("Linked", "Связано"), r.linked),
            t.dim(),
        );
        if r.group() == 0 && r.suffix.is_empty() {
            self.put(
                a,
                0,
                11,
                l.tr("LAUNCH AGENT", "ЗАПУСТИТЬ АГЕНТА"),
                t.role_fg_bold(Role::Iris),
            );
            let missing = l.tr("not configured", "не задано");
            let tree = if r.tree.is_empty() {
                l.tr("new · automatic", "новое · автоматически").into()
            } else {
                format!("{} · {}", l.tr("new", "новое"), r.tree)
            };
            let prompt = if r.prompt.is_empty() {
                r.caption()
            } else {
                r.prompt.clone()
            };
            let prompt = format!("«{}»", prompt.lines().next().unwrap_or(missing));
            for (i, (field, value)) in [
                (
                    l.tr("Program", "Программа"),
                    program.map(|a| a.slug()).unwrap_or(missing),
                ),
                (
                    l.tr("Branch", "Ветка"),
                    if r.branch.is_empty() {
                        l.tr("automatic", "автоматически")
                    } else {
                        &r.branch
                    },
                ),
                (l.tr("Tree", "Дерево"), tree.as_str()),
                (l.tr("Prompt", "Промпт"), prompt.as_str()),
            ]
            .iter()
            .enumerate()
            {
                self.put(a, 0, 12 + i as u16, field, t.key_desc());
                self.put(
                    a,
                    12,
                    12 + i as u16,
                    format!(" {value} ▾ "),
                    t.surface_raised(),
                )
            }
            self.put(
                a,
                0,
                17,
                l.tr(
                    "The agent receives the task text.",
                    "Агент получит текст задачи.",
                ),
                t.dim(),
            );
            self.put(a, 0, 19, " Enter ", t.section_badge(Role::Iris));
            self.put(
                a,
                8,
                19,
                l.tr("Launch agent", "Запустить агента"),
                t.role_fg_bold(Role::Text),
            );
        } else {
            self.put(a, 0, 11, &r.gate, t.role_fg(Role::Gold));
            self.put(
                a,
                0,
                13,
                r.task.result.as_deref().unwrap_or_default(),
                t.text(),
            )
        }
        for (i, s) in [
            l.tr("O open in browser", "О открыть в браузере"),
            l.tr("Q quote in message", "Ц цитировать в сообщение"),
            l.tr("P to Pocket", "В в Карман"),
        ]
        .iter()
        .enumerate()
        {
            self.put(a, 0, 21 + i as u16, s, t.key_desc())
        }
    }
}

#[test]
fn unconfigured_trackers_are_hidden() {
    use crate::commands::tree::tui::theme::PaletteName;
    let mut v = ViewState::default();
    v.offline = vec!["jira".into(), "Linear".into(), "github".into()];
    let a = Rect::new(0, 0, 35, 30);
    let mut b = Buffer::empty(a);
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    Paint {
        b: &mut b,
        t: &t,
        l: UiLang::En,
    }
    .rail(a, &v);
    let text = b
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>()
        .to_lowercase();
    assert!(text.contains("github") && !text.contains("jira") && !text.contains("linear"));
}
