#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{Role, Tier},
    ui::{
        editor_chrome::*,
        system::panel::{ChromePanelSpec, Panel},
    },
};
use ratatui_core::{style::Style, text::Line};
use vibe_agents::automations::{Caller, Cause, Lane, Rule, preferences::Defaults};
mod render;
pub(super) use render::draw;
#[cfg(test)]
pub(in super::super) mod frames;
#[derive(Default)]
struct Row {
    name: String,
    agent: String,
    prompt: String,
    when: String,
    next: String,
    last: String,
    mark: String,
    disabled: bool,
    details: Vec<String>,
    runs: Vec<(String, String)>,
    minutes: Vec<u16>,
    lane: Lane,
    path: PathBuf,
    source: String,
}
#[derive(Default)]
pub(super) struct StateView {
    rows: Vec<Row>,
    cursor: usize,
    creating: Option<String>,
    expanded: bool,
    notice: String,
    delete: bool,
    review: bool,
    reviewed: std::cell::Cell<bool>,
    waits: Vec<(String, String, String)>,
    log: Vec<(String, String, String)>,
    total: usize,
    failures: usize,
    upcoming: String,
}
impl StateView {
    pub(super) fn load(&mut self, root: &std::path::Path, l: UiLang) {
        let dir = root.join(".vibe/agents/automations");
        let mut rows = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|x| x != "md")
                || !entry.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            let Ok(source) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(rule) = Rule::parse(&source) else {
                self.notice = l.tr("Invalid rule", "Ошибка правила").into();
                continue;
            };
            let m = rule.meta();
            let when = m.schedule.clone().unwrap_or_else(|| m.on.join(", "));
            let next = rule
                .schedule()
                .and_then(|s| s.next(chrono::Utc::now().timestamp()))
                .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                .map_or_else(
                    || l.tr("on event", "по событию").into(),
                    |d| d.format("%H:%M UTC").to_string(),
                );
            let mut row = Row {
                name: m.name.clone(),
                agent: m.agent.clone(),
                prompt: rule.prompt().lines().next().unwrap_or_default().into(),
                when: when.clone(),
                next,
                last: "—".into(),
                disabled: !m.enabled,
                mark: if m.schedule.is_some() { "◷" } else { "◆" }.into(),
                details: vec![
                    when,
                    rule.prompt().lines().next().unwrap_or_default().into(),
                    root.display().to_string(),
                    m.results_to.clone().unwrap_or_default(),
                    format!("{} min", m.grace_minutes),
                ],
                path,
                source,
                ..Default::default()
            };
            if let Some(old) = self
                .rows
                .iter_mut()
                .find(|r| r.path == row.path && r.source == row.source)
            {
                row.lane = std::mem::take(&mut old.lane);
                row.disabled = old.disabled;
            }
            rows.push(row)
        }
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        self.rows = rows;
        self.cursor = 0;
        self.creating = None;
        self.review = false;
        self.delete = false;
    }
}
// A local receipt records the exact saved text. Never use a workspace file
// as authority to bypass the manual review gate.
fn save_draft(dir: &std::path::Path, name: &str, source: &str) -> anyhow::Result<()> {
    use std::io::Write;
    let mut receipt = tempfile::NamedTempFile::new_in(dir)?;
    let digest = Rule::save(dir, Caller::Owner, source, true).map_err(anyhow::Error::msg)?;
    receipt.write_all(digest.as_bytes())?;
    receipt.as_file().sync_all()?;
    receipt.persist(dir.join(format!("{name}.trust")))?;
    Ok(())
}
pub(super) fn input(app: &mut WorkspaceApp, k: KeyEvent) -> Option<Control<AppEvent>> {
    let l = app.lang;
    let v = &mut app.roster.automation;
    v.notice.clear();
    let stage = &mut app.roster.pult.stage;
    if let Some(mut name) = v.creating.take() {
        match k.code {
            K::Esc => return Some(Control::Changed),
            K::Backspace => {
                name.pop();
            }
            K::Char(c)
                if name.len() < 64 && (c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) =>
            {
                name.push(c)
            }
            K::Enter if !name.is_empty() => {
                let Ok(source) = Defaults::load().draft(
                    Caller::Owner,
                    &name,
                    l.tr("Describe the task", "Опишите задачу"),
                ) else {
                    v.notice = l.tr("Invalid rule", "Ошибка правила").into();
                    v.creating = Some(name);
                    return Some(Control::Changed);
                };
                let dir = app.root.join(".vibe/agents/automations");
                if std::fs::create_dir_all(&dir).is_ok()
                    && inside(&app.root, &dir)
                    && save_draft(&dir, &name, &source).is_ok()
                {
                    v.load(&app.root, l);
                    v.cursor = v
                        .rows
                        .iter()
                        .position(|r| r.name == name)
                        .unwrap_or_default();
                    edit(app, dir.join(format!("{name}.md")));
                    return Some(Control::Changed);
                }
                v.notice = l
                    .tr("Cannot create rule", "Не удалось создать правило")
                    .into();
            }
            _ => {}
        }
        v.creating = Some(name);
        return Some(Control::Changed);
    }
    if v.review {
        v.review = false;
        if stage.paused.is_none() && k.code == K::Char('1') && v.reviewed.replace(false) {
            let r = v.rows.get_mut(v.cursor)?;
            match manual(r, l) {
                Ok(args) => {
                    app.roster.tab = Tab::Other;
                    if let Err(e) = app.new_hosted(args, false) {
                        app.worktree_notice(&e.to_string());
                    }
                }
                Err(err) => v.notice = err.into(),
            }
        }
        return Some(Control::Changed);
    }
    if v.delete {
        v.delete = false;
        if k.code == K::Char('1')
            && let Some(r) = v.rows.get(v.cursor)
        {
            if inside(&app.root, &r.path)
                && Defaults::load().delete(Caller::Owner, &r.path, &r.source, true) == Ok(true)
            {
                v.rows.remove(v.cursor);
                v.cursor = v.cursor.saturating_sub(1)
            } else {
                v.notice = changed(l).into()
            }
        }
        return Some(Control::Changed);
    }
    match k.code {
        K::Esc => app.roster.tab = Tab::Other,
        K::Down => v.cursor = (v.cursor + 1).min(v.rows.len().saturating_sub(1)),
        K::Up => v.cursor = v.cursor.saturating_sub(1),
        K::F(9) => v.expanded = !v.expanded,
        K::Char('k' | 'K' | 'л' | 'Л') => {
            let action = if stage.paused.is_some() {
                "resume"
            } else {
                "pause"
            };
            stage.action(action, None);
            app.roster.tab = Tab::Other;
        }
        K::Char('n' | 'N' | 'т' | 'Т') => v.creating = Some(Defaults::load().initial_name()),
        code => {
            let r = v.rows.get_mut(v.cursor)?;
            match code {
                K::Char(' ') => r.disabled = !r.disabled,
                K::Delete => {
                    if !inside(&app.root, &r.path) {
                        v.notice = changed(l).into();
                        return Some(Control::Changed);
                    }
                    match Defaults::load().delete(Caller::Owner, &r.path, &r.source, false) {
                        Ok(true) => {
                            v.rows.remove(v.cursor);
                            v.cursor = v.cursor.saturating_sub(1);
                            return Some(Control::Changed);
                        }
                        Err(_) => {
                            v.notice = changed(l).into();
                            return Some(Control::Changed);
                        }
                        Ok(false) => v.delete = true,
                    }

                    v.notice = format!(
                        "{}?  {}",
                        r.name,
                        l.tr("1 Delete · 3 Cancel", "1 Удалить · 3 Отмена")
                    )
                }
                K::F(4) => {
                    let path = r.path.clone();
                    edit(app, path)
                }
                K::Enter if stage.paused.is_none() => {
                    v.reviewed.set(false);
                    v.review = true;
                    v.notice = l
                        .tr(
                            "1 Trust this text · 3 Skip",
                            "1 Доверять этому тексту · 3 Пропустить",
                        )
                        .into();
                }
                _ => return None,
            }
        }
    }
    Some(Control::Changed)
}

pub(in super::super) fn footer(
    a: Rect,
    b: &mut Buffer,
    t: &Theme,
    l: UiLang,
    bot: bool,
    hint: &str,
    items: Vec<(String, Role)>,
) {
    let row = |i| Rect::new(a.x, a.bottom() - i, a.width, 1);
    b.set_stringn(
        a.x,
        a.bottom() - 3,
        display_text(hint, t.tier() == Tier::T0, l),
        a.width as usize,
        t.key_desc(),
    );
    let segments = items
        .into_iter()
        .map(|(text, role)| StatusSegmentStyled {
            text,
            role: Some(role),
            bold: false,
        })
        .collect::<Vec<_>>();
    draw_agents_status(
        row(2),
        &segments,
        Some(&ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        }),
        t,
        b,
    );
    draw_agents_fkeys(
        row(1),
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("New", "Новый")),
            ("F3", l.tr("Changes", "Изменения")),
            (
                "F4",
                if bot {
                    l.tr("Inspector", "Инспектор")
                } else {
                    l.tr("Edit", "Изменить")
                },
            ),
            ("F5", l.tr("Send", "Отправить")),
            ("F6", l.tr("Pocket", "Карман")),
            ("F7", l.tr("Find", "Найти")),
            ("F8", l.tr("Interrupt", "Прервать")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        b,
    )
}

fn manual(row: &mut Row, l: UiLang) -> Result<Vec<String>, &'static str> {
    if std::fs::read_to_string(&row.path).ok().as_ref() != Some(&row.source) {
        return Err(changed(l));
    }
    let rule = Rule::parse(&row.source)?;
    rule.local_launch()?;
    let provider = Tier1Agent::from_app(&rule.meta().agent).ok_or("Unknown agent")?;
    let trust = rule.trust(Caller::Owner)?;
    let mut args = Vec::new();
    row.lane.enqueue(Caller::Owner, Cause::Manual)?;
    row.lane.dispatch(
        &rule,
        &trust,
        true,
        |_, _| Err("Precheck requires host executor"),
        |_, _, rule, gate| {
            gate.accept()?;
            args = vec![
                "agents".into(),
                "new".into(),
                "--agent".into(),
                provider.slug().into(),
                "--permission-mode".into(),
                "ask".into(),
                "--from".into(),
                "current".into(),
                "--prompt".into(),
                format!("{}\n{}", rule.origin(l == UiLang::Ru), rule.prompt()),
            ];
            Ok(())
        },
    )?;
    Ok(args)
}

fn changed(l: UiLang) -> &'static str {
    l.tr(
        "Text changed since last trust",
        "Текст изменился с последнего доверия",
    )
}
fn inside(root: &std::path::Path, path: &std::path::Path) -> bool {
    root.canonicalize().is_ok_and(|base| {
        path.canonicalize()
            .is_ok_and(|p| p.starts_with(base.join(".vibe/agents/automations")))
    })
}
fn edit(app: &mut WorkspaceApp, path: PathBuf) {
    if !inside(&app.root, &path) || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        app.roster.automation.notice = changed(app.lang).into();
        return;
    }
    let slot = app.roster.pult.stage.layout.view.focus;
    super::super::agents_host::open_link(app, path, 1, 1, slot);
}
