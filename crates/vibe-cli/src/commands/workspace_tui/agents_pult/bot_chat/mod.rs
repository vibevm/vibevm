#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{
    editor_chrome::*,
    system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::text::Line;
use std::path::{Path, PathBuf};
use vibe_agents::{
    automations::Caller,
    bots::{Bot, Home, preferences::Bots},
};
#[derive(Default)]
pub(in super::super) struct Chat {
    pub name: String,
    pub agent: String,
    pub home: Home,
    pub notes: String,
    pub pocket: Vec<String>,
    pub pending: bool,
    pub path: Option<PathBuf>,
    pub failed: bool,
    pub disabled: bool,
    pub root: Option<PathBuf>,
}
// Apply the same gate to rendering and keyboard navigation. Load settings only
// for explicit bot identities, never for ordinary chats or worktree pins.
pub(super) fn roster_filter(rows: &[AgentStatusRecord]) -> impl Fn(&SetMember) -> bool + '_ {
    let bots: BTreeMap<_, _> = rows
        .iter()
        .filter(|r| {
            r.lead.details.agent_type.as_deref() == Some("bot") || r.owner.id.0.starts_with("bot:")
        })
        .map(|r| (SetMember::agent(r), r))
        .collect();
    let enabled = std::cell::OnceCell::new();
    move |m| {
        let row = bots.get(m);
        if row.is_none() && !rail::bot_member(m) {
            return true;
        }
        if let Some(r) = row.filter(|r| r.owner.local) {
            let root = Path::new(&r.owner.workspace.worktree_id);
            if root.is_absolute() {
                return settings(root).enabled().is_ok();
            }
        }
        *enabled.get_or_init(|| settings(Path::new(".")).enabled().is_ok())
    }
}
fn settings(root: &Path) -> Bots {
    crate::commands::prefs::load(root)
        .map(|p| layered(&p.raw))
        .unwrap_or_else(|_| Bots::load())
}
fn layered(raw: &vibe_settings::loader::LayeredRaw) -> Bots {
    // Check presence before register defaults can mask the legacy switch.
    let layers = [&raw.l3, &raw.l2, &raw.l1];
    let enabled = layers
        .iter()
        .find_map(|t| t.get("agents")?.get("bots")?.get("enabled")?.as_bool())
        .or_else(|| {
            layers
                .iter()
                .find_map(|t| t.get("agents")?.get("bots_enabled")?.as_bool())
        })
        .unwrap_or(true);
    let mut agents = toml::Table::new();
    agents.insert("bots_enabled".into(), enabled.into());
    Bots::resolved(agents)
}
impl Chat {
    pub(in super::super) fn open(root: &Path, state: &Path) -> Option<Self> {
        if settings(root).enabled().is_err() {
            return Some(Self {
                disabled: true,
                root: Some(root.into()),
                ..Default::default()
            });
        }
        let mut defs = std::fs::read_dir(root.join(".vibe/agents/bots"))
            .ok()?
            .flatten()
            .filter(|e| {
                e.path().extension().is_some_and(|s| s == "md")
                    && e.file_type().is_ok_and(|t| t.is_file())
            })
            .collect::<Vec<_>>();
        defs.sort_by_key(|e| e.file_name());
        let file = defs.first()?.path();
        let bot = Bot::parse(&std::fs::read_to_string(&file).ok()?, false).ok()?;
        let d = bot.definition();
        use std::hash::{Hash, Hasher};
        let mut key = std::collections::hash_map::DefaultHasher::new();
        file.canonicalize().ok()?.hash(&mut key);
        let path = state.join(format!("home-{:016x}.json", key.finish()));
        let home = if path.try_exists().ok()? {
            Home::load(&path).ok()?
        } else {
            Home {
                sleeping: true,
                ..Default::default()
            }
        };
        Some(Self {
            root: Some(root.into()),
            name: d.name.clone(),
            agent: d.agent.clone(),
            home,
            path: Some(path),
            ..Default::default()
        })
    }
    pub(super) fn key(&mut self, k: KeyEvent) -> bool {
        if k.code == K::Esc && (self.disabled || !self.pending) {
            return false;
        }
        if self.disabled {
            return true;
        }
        let prefs = self
            .root
            .as_deref()
            .map(settings)
            .unwrap_or_else(Bots::load);
        if prefs.enabled().is_err() {
            self.disabled = true;
            self.pending = false;
            return true;
        }

        if self.pending {
            if k.code == K::Char('1') {
                let _ = self.home.reset(Caller::Owner, true);
            }
            self.pending = false;
        } else {
            match k.code {
                K::Esc => return false,
                K::Enter if k.modifiers.contains(M::SHIFT) => self.home.thread.draft.push('\n'),
                K::Enter => {
                    if let Err("bots disabled") = self
                        .home
                        .send_with(&chrono::Local::now().format("%H:%M").to_string(), &prefs)
                    {
                        self.disabled = true;
                        return true;
                    }
                }
                K::Backspace => {
                    self.home.thread.draft.pop();
                }
                K::Char('Н' | 'N') if self.home.thread.draft.is_empty() => self.pending = true,
                K::Char(c)
                    if !k.modifiers.intersects(M::CONTROL | M::ALT)
                        && !c.is_control()
                        && self.home.thread.draft.len() < 65536 =>
                {
                    self.home.thread.draft.push(c)
                }
                _ => {}
            }
        }
        if let Some(path) = &self.path {
            self.failed = self.home.save(path).is_err()
        }
        true
    }
}
fn ribbon(a: Rect, p: &mut Paint) -> Rect {
    let l = p.lang;
    let specs = [
        (
            27,
            "Launch",
            "Запуск",
            "+ New   From task",
            "+ Новый   Из задачи",
            "Repeat ×N  Templates ▾",
            "Повторить ×N  Шаблоны ▾",
        ),
        (
            23,
            "Control",
            "Управление",
            "Enter   Interrupt",
            "Войти   Прервать",
            "Continue   Reply ▾",
            "Продолжить   Ответ ▾",
        ),
        (
            24,
            "Context",
            "Контекст",
            "Send   Reply",
            "Передать   Ответить",
            "Resume   Snapshot",
            "Возобновить   Снимок",
        ),
        (
            21,
            "Attention",
            "Внимание",
            "Next waiting",
            "Следующий ждущий",
            "Read   Mute ▾",
            "Прочитано   Тише ▾",
        ),
        (
            20,
            "Result",
            "Итог",
            "Changes   PR ▾",
            "Изменения   PR ▾",
            "Merge   Remove",
            "Слить   Убрать",
        ),
    ];
    let rh = agents_ribbon_height(a.width, a.height, true);
    let tabs = [
        ('A', 'А', "Agent", "Агент"),
        ('T', 'Т', "Text", "Текст"),
        ('V', 'В', "View", "Вид"),
        ('R', 'П', "Review", "Проверка"),
    ]
    .into_iter()
    .map(|(en, ru, x, y)| AgentsRibbonTab {
        key: if l == UiLang::Ru { ru } else { en },
        label: l.tr(x, y).into(),
    })
    .collect();
    let groups = specs
        .into_iter()
        .map(|(width, en, ru, x, y, u, v)| AgentsRibbonGroup {
            width,
            label: l.tr(en, ru).into(),
            row1: vec![l.tr(x, y).into()],
            row2: vec![l.tr(u, v).into()],
        })
        .collect();
    draw_agents_ribbon(
        Rect { height: rh, ..a },
        &AgentsRibbonSpec {
            tabs,
            groups,
            active_tab: 0,
            expanded: true,
            right_context: String::new(),
            all_commands_label: l.tr("All commands", "Все команды").into(),
        },
        p.theme,
        p.buf,
    );
    Rect::new(a.x, a.y + rh, a.width, a.height - rh - 3)
}
pub(super) fn draw(s: &mut Pult, p: &mut Paint, full: Rect, rows: &[AgentStatusRecord]) {
    if full.width < 24 || full.height < 14 {
        return;
    }
    let t = p.theme;
    let l = p.lang;
    if s.bot.as_ref().is_some_and(|c| c.disabled) {
        p.clear(full);
        p.line(
            full,
            1,
            l.tr("Bots disabled", "Боты отключены"),
            t.role_fg_bold(Role::Gold),
        );
        p.line(full, 3, "agents.bots.enabled", t.text());
        p.line(full, 5, l.tr("Esc — Back", "Esc — Назад"), t.key_desc());
        return;
    }
    let body = if desk::active(s, full) && !desk::grid(s) {
        desk::chrome(s, p, full, rows)
    } else {
        ribbon(full, p)
    };
    p.clear(Rect::new(full.x, full.bottom() - 3, full.width, 3));
    let chat = s.bot.as_ref().unwrap();
    let home = &chat.home;
    let side = home.sides.len();
    let mail = home.mail.len();
    let w = if body.width >= 92 { 32 } else { 0 };
    if w > 0 {
        let a = Rect { width: w, ..body };
        let rest = Rect::new(a.x, a.y + 3, w, a.height.saturating_sub(3));
        rail::draw(s, p, rest, rows, true, true);
        p.clear(Rect::new(a.x, a.y, w, 5));
        desk::roster(
            p,
            Rect { height: 2, ..a },
            rows.iter().filter(|r| !r.ended).count() + 1,
            s.project(rows).waiting,
        );
        p.line(a, 1, "─".repeat(w.into()), t.dim());
        draw_section_header(
            Rect::new(a.x, a.y + 2, w, 1),
            l.tr("BOTS", "БОТЫ"),
            1,
            Role::Iris,
            true,
            t,
            p.buf,
        );
        p.line(
            a,
            3,
            format!(" ▌ ✦ {:<16} {}", chat.name, chat.agent),
            t.role_fg_bold(Role::Text),
        );
        p.line(
            a,
            4,
            format!(
                " ▌   {} {side} {}",
                l.tr("runs", "ведёт"),
                if mail > 0 {
                    l.tr("· new mail", "· новое письмо")
                } else {
                    ""
                }
            ),
            t.key_desc(),
        );
        if !chat.pocket.is_empty() && a.height >= 12 {
            let f = Rect::new(a.x, a.bottom() - 3, w, 3);
            p.clear(f);
            p.line(
                f,
                0,
                format!(
                    " {} {}",
                    l.tr("Pocket", "Карман"),
                    s.stage
                        .pocket
                        .search(None, None, "")
                        .count()
                        .max(chat.pocket.len())
                ),
                t.role_fg_bold(Role::Text),
            );
            for (i, text) in chat.pocket.iter().take(2).enumerate() {
                p.line(f, i + 1, format!(" “ {text}"), t.key_desc())
            }
        }
    }
    let status = if home.sleeping {
        l.tr("sleeping · wakes on mail", "спит · проснётся на письмо")
    } else {
        l.tr("awake", "на связи")
    };
    let title = format!(
        "{} {} · {} · {}",
        p.glyph("*", "✦"),
        chat.name,
        l.tr("home chat", "домашний чат"),
        chat.agent
    );
    let inner = Panel::paint_chrome(
        Rect::new(body.x + w, body.y, body.width - w, body.height),
        ChromePanelSpec {
            left_title: Line::styled(title, t.role_fg_bold(Role::Text)),
            right_title: Some(Line::styled(status, t.role_fg(Role::Foam))),
            bottom_right: Some(Line::styled(
                l.tr("N — new chat…", "Н — новая беседа…"),
                t.key_desc(),
            )),
            border_style: t.role_fg(Role::Iris),
            bg: t.base(),
            rounded: true,
            focused: true,
            inset_x: 1,
        },
        t,
        p.buf,
    )
    .inner;
    let mut y = 1;
    let h = inner.height as usize;
    let messages = &home.thread.messages;
    for msg in messages.iter().skip(messages.len().saturating_sub(3)) {
        if y + 1 >= h.saturating_sub(4) {
            break;
        }
        let (author, role) = if msg.bot {
            (l.tr("bot", "бот"), Role::Iris)
        } else {
            (l.tr("you", "вы"), Role::Gold)
        };
        p.line(inner, y, format!(" {author}"), t.role_fg_bold(role));
        if inner.width > 10 {
            p.line(
                Rect::new(inner.right() - 7, inner.y, 7, inner.height),
                y,
                &msg.time,
                t.dim(),
            )
        }
        y += 1;
        for line in msg.text.lines().take(2) {
            p.line(
                inner,
                y,
                format!("   {line}"),
                if msg.bot { t.key_desc() } else { t.text() },
            );
            y += 1
        }
        y += 1;
    }
    let content = Rect {
        height: inner.height.saturating_sub(4),
        ..inner
    };
    p.line(
        content,
        y,
        format!(" {} · {side}", l.tr("SIDE CHATS", "ПОБОЧНЫЕ ЧАТЫ")),
        t.role_fg_bold(Role::Muted),
    );
    y += 1;
    for thread in home.sides.iter().take(3) {
        p.line(content, y, format!("   ↳ {}", thread.title), t.text());
        y += 1
    }
    y += 1;
    p.line(
        content,
        y,
        format!(
            " {} · {mail} {}",
            l.tr("MAIL", "ПИСЬМА"),
            l.tr("new", "новое")
        ),
        t.role_fg_bold(Role::Muted),
    );
    for (i, text) in home.mail.iter().rev().take(2).enumerate() {
        p.line(content, y + 1 + i, format!("   ✉ {text}"), t.text());
    }
    if h >= 4 {
        let header = if chat.failed {
            l.tr("Save failed", "Ошибка записи")
        } else if chat.pending {
            l.tr(
                "New chat? 1 Confirm · 3 Cancel",
                "Новая беседа? 1 Да · 3 Отмена",
            )
        } else {
            l.tr("draft — not sent yet", "черновик — ещё не отправлен")
        };
        p.line(
            inner,
            h - 4,
            format!(
                "─ {header} {}",
                "─".repeat(
                    inner
                        .width
                        .saturating_sub(header.chars().count() as u16 + 3)
                        as usize
                )
            ),
            t.role_fg(Role::Gold),
        );
        p.buf.set_style(
            Rect::new(inner.x, inner.bottom() - 3, inner.width, 2),
            t.surface_band(),
        );
        p.line(inner, h - 3, format!(" › {}", home.thread.draft), t.text());
        p.line(
            inner,
            h - 2,
            if home.sleeping {
                l.tr(
                    " Enter — send to bot · Shift+Enter — new line · bot will wake",
                    " Enter — отправить боту · Shift+Enter — новая строка · бот проснётся",
                )
            } else {
                l.tr(
                    " Enter — send to bot · Shift+Enter — new line",
                    " Enter — отправить боту · Shift+Enter — новая строка",
                )
            },
            t.dim(),
        );
    }
    let hint = if l == UiLang::Ru {
        format!(
            "Бот: ведёт {side} побочных чата · письма будят домашний чат · задачи — в ⇧3 Задачи"
        )
    } else {
        format!("Bot: {side} side chats · mail wakes home chat · tasks under ⇧3 Tasks")
    };
    super::super::agents_bridge::automations::footer(
        full,
        p.buf,
        t,
        l,
        true,
        &hint,
        vec![
            (chat.name.clone(), Role::Text),
            (
                status.split('·').next().unwrap_or_default().into(),
                Role::Foam,
            ),
            (format!("{mail} {}", l.tr("mail", "письмо")), Role::Gold),
            (chat.notes.clone(), Role::Subtext),
        ],
    );
}
#[cfg(test)]
pub(in super::super) mod frames;
