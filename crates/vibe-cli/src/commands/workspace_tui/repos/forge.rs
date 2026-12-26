#![deny(unsafe_code)]
use super::{UiLang, safe, surface::Panel};
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    widgets::Widget,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui_widgets::paragraph::Paragraph;
use std::{
    path::Path,
    sync::mpsc::{self, Receiver},
};
use vibe_wt::forge::{
    watch::{self, Transition},
    workflow::{State, Status},
    workspace::{self, Snapshot},
};

#[derive(Clone, Copy, PartialEq)]
enum Preview {
    Merge,
    Close,
    Reopen,
}
impl Preview {
    fn label(self, l: UiLang) -> &'static str {
        match self {
            Self::Merge => l.tr("Merge", "Слить"),
            Self::Close => l.tr("Close", "Закрыть"),
            Self::Reopen => l.tr("Reopen", "Открыть снова"),
        }
    }
}
#[derive(Default)]
pub(super) struct Strip {
    current: Option<Snapshot>,
    planning: Option<Receiver<String>>,
    proposal: Option<String>,
    painted: std::cell::Cell<Option<std::time::Instant>>,
    watched: bool,
    transition: Option<Transition>,
    watch_error: bool,
    rx: Option<Receiver<Option<Snapshot>>>,
    preview: Option<Preview>,
    checking: Option<(Snapshot, Preview, UiLang)>,
    notice: Option<String>,
    next_poll: Option<std::time::Instant>,
    preferences: vibe_wt::forge::preferences::GitPreferences,
}
fn watch_dir() -> std::io::Result<std::path::PathBuf> {
    vibe_core::settings::settings_dir()
        .map(|p| p.join("state/forge"))
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}
fn next(s: &Snapshot, l: UiLang) -> String {
    let r = &s.review;
    if s.cached_age.is_some() {
        return l.tr("Next: refresh", "Дальше: обновить").into();
    }
    let step = Status {
        branch: &s.branch,
        remote: "origin",
        base: &r.base,
        review: r.number,
        state: r.state,
        upstream: true,
        checks: Some(&r.checks),
        head: &s.head,
        ..Default::default()
    }
    .next(matches!(l, UiLang::Ru));
    if step.action.is_none() {
        format!("{}: {}", l.tr("Next", "Дальше"), step.line)
    } else {
        step.line
    }
}
fn gate(old: &Snapshot, s: &Snapshot, action: Preview, l: UiLang) -> Result<(), String> {
    let r = &s.review;
    let changed = || {
        l.tr("Review changed · Refresh", "Запрос изменился · Обновить")
            .to_owned()
    };
    if old.repository != s.repository
        || old.branch != s.branch
        || old.review.number != r.number
        || old.review.base != r.base
        || s.cached_age.is_some()
    {
        return Err(changed());
    }
    if action == Preview::Merge {
        let ru = matches!(l, UiLang::Ru);
        r.checks.gate(&old.review.checks.head, &r.checks.head, ru)?;
        r.checks.gate(&old.review.checks.head, &s.head, ru)?;
        if r.state != State::Ready {
            return Err(l.tr("Merge blocked", "Слияние заблокировано").into());
        }
    } else if old.review.checks.head != r.checks.head
        || (r.state == State::Closed) != (action == Preview::Reopen)
        || matches!(r.state, State::Merged | State::Absent)
    {
        return Err(changed());
    }
    Ok(())
}
fn breakdown(s: &Snapshot, l: UiLang) -> String {
    use vibe_wt::forge::ci::Check;
    let mut lines = vec![];
    for (failed, label) in [
        (true, l.tr("Failing", "Ошибки")),
        (false, l.tr("Pending", "В работе")),
    ] {
        let names = s
            .details
            .iter()
            .filter(|d| {
                if failed {
                    d.state == Check::Failed
                } else {
                    matches!(d.state, Check::Queued | Check::Running)
                }
            })
            .take(3)
            .map(|d| safe(&d.name))
            .collect::<Vec<_>>();
        if !names.is_empty() {
            lines.push(format!("{label}: {}\n", names.join(", ")))
        }
    }
    lines.concat()
}
fn preferences(
    mut raw: vibe_settings::loader::LayeredRaw,
) -> Option<vibe_wt::forge::preferences::GitPreferences> {
    // The registered selector accepts only named modes. Normalize the
    // numeric file form in the layered host table before validation,
    // then restore seconds only for the scheduler.
    let seconds = (|| {
        let cadence = raw
            .l1
            .get_mut("agents")?
            .get_mut("git")?
            .get_mut("pr_auto_refresh")?;
        vibe_wt::forge::preferences::GitPreferences::normalize_poll(cadence)
    })();
    let mut git = vibe_settings::agents::AgentSettings::resolve_checked(&raw)
        .ok()?
        .values
        .remove("git")?;
    if let Some(n) = seconds {
        git.as_table_mut()?
            .insert("pr_auto_refresh".into(), (n.min(86400) as i64).into());
    }
    git.try_into().ok()
}
impl Strip {
    pub(super) fn active(&self) -> bool {
        self.preview.is_some()
    }
    pub(super) fn refresh(&mut self, root: &Path, offline: bool) {
        if self.rx.is_some() {
            return;
        }
        self.next_poll = None;
        self.preferences = crate::commands::prefs::load(root)
            .ok()
            .and_then(|loaded| preferences(loaded.raw))
            .unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let root = root.to_owned();
        let network = vibe_net::current();
        let _ = std::thread::Builder::new().spawn(move || {
            let http = vibe_wt::forge::ReqwestTransport::routed(|builder| {
                vibe_net::http::route_in(&network, builder, vibe_net::http::Ambient::Refuse)
                    .map_err(|_| vibe_wt::forge::ForgeError::Transport)
            });
            let _ = workspace::refresh(&root, offline, &http, |s| {
                let _ = tx.send(s);
            });
        });
    }
    pub(super) fn poll(&mut self, root: &Path, offline: bool) -> bool {
        if let Some(rx) = &self.planning {
            match rx.try_recv() {
                Ok(text) => self.proposal = Some(text),
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => (),
            }
            self.planning = None;
            return true;
        }
        if !offline
            && !self.active()
            && self
                .next_poll
                .is_some_and(|t| std::time::Instant::now() >= t)
        {
            self.refresh(root, false);
            return true;
        }
        let Some(rx) = &self.rx else { return false };
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(s) => {
                    changed = true;
                    self.preview = None;
                    if let Some(new) = &s
                        && new.cached_age.is_none()
                        && let Some((old, a, l)) = self.checking.take()
                    {
                        self.notice = Some(match gate(&old, new, a, l) {
                            Ok(()) => format!(
                                "{} · {}",
                                a.label(l),
                                l.tr("Preview only · no changes", "Предпросмотр · без изменений")
                            ),
                            Err(reason) => reason,
                        });
                    }
                    if let Some(snapshot) = &s {
                        match watch_dir().and_then(|dir| watch::observe(&dir, snapshot)) {
                            Ok((active, event)) => {
                                self.watch_error = false;
                                if self.watched != active {
                                    self.notice = None;
                                }
                                self.watched = active;
                                if event.is_some()
                                    || !active
                                    || matches!(
                                        snapshot.review.checks.state(),
                                        vibe_wt::forge::ci::Check::Queued
                                            | vibe_wt::forge::ci::Check::Running
                                    )
                                    || self.current.as_ref().is_none_or(|old| {
                                        watch::Key::from(old) != watch::Key::from(snapshot)
                                    })
                                {
                                    self.transition = event;
                                }
                            }
                            Err(_) => self.watch_error = true,
                        }
                    } else {
                        self.transition = None;
                        self.watched = false;
                    }
                    self.current = s;
                }
                Err(mpsc::TryRecvError::Empty) => return changed,
                Err(_) => {
                    self.rx = None;
                    if !offline && let Some(s) = self.current.as_ref() {
                        use vibe_wt::forge::ci::Check;
                        let checks = &s.review.checks;
                        let settled = checks.complete
                            && !checks.checks.is_empty()
                            && !matches!(
                                checks.state(),
                                Check::Unknown | Check::Queued | Check::Running
                            );
                        let selected = self
                            .painted
                            .get()
                            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2));
                        self.next_poll = self
                            .preferences
                            .next_poll(s.review.state, selected, self.watched, settled)
                            .map(|d| std::time::Instant::now() + d);
                    }
                    if let Some((_, _, l)) = self.checking.take() {
                        self.notice = Some(l.tr("Refresh failed", "Ошибка обновления").into());
                    }
                    return true;
                }
            }
        }
    }
    pub(super) fn handle(&mut self, key: KeyEvent, root: &Path, offline: bool, l: UiLang) -> bool {
        if self.proposal.take().is_some() && key.code == KeyCode::Esc {
            return true;
        }
        if !self.active()
            && key.modifiers == KeyModifiers::CONTROL
            && key.code == KeyCode::Char('p')
        {
            if self.planning.is_none() {
                let root = root.to_owned();
                let base = self.current.as_ref().map(|s| s.review.base.clone());
                let (tx, rx) = mpsc::channel();
                self.planning = Some(rx);
                std::thread::spawn(move || {
                    let prefs = crate::commands::prefs::load(&root)
                        .ok()
                        .and_then(|v| preferences(v.raw));
                    let plan =
                        prefs.and_then(|p| workspace::proposal(&root, &p, base.as_deref()).ok());
                    let text = match plan {
                        Some(p) => p.summary(matches!(l, UiLang::Ru)),
                        None => l.tr("Preview unavailable", "Просмотр недоступен").into(),
                    };
                    let _ = tx.send(text);
                });
            }
            return true;
        }
        let Some(s) = &self.current else { return false };
        if let Some(a) = self.preview {
            match key.code {
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('3') => self.preview = None,
                KeyCode::Char('1') => {
                    self.preview = None;
                    self.checking = Some((s.clone(), a, l));
                    self.refresh(root, offline)
                }
                _ => (),
            }
            return true;
        }
        if self.rx.is_some() || offline || key.modifiers != KeyModifiers::CONTROL {
            return false;
        }
        if key.code == KeyCode::Char('w') {
            if s.review.state == State::Merged {
                return false;
            }
            let Ok(watching) = watch_dir().and_then(|dir| watch::toggle(&dir, s)) else {
                self.watch_error = true;
                return true;
            };
            self.transition = None;
            self.watched = watching;
            self.watch_error = false;
            self.notice = Some(
                if watching {
                    l.tr("Watching PR", "Отслеживание PR")
                } else {
                    l.tr("Watch stopped", "Отслеживание остановлено")
                }
                .into(),
            );
            self.next_poll = Some(std::time::Instant::now());
            return true;
        }
        self.notice = None;
        self.transition = None;
        self.preview = match key.code {
            KeyCode::Char('g') if !matches!(s.review.state, State::Closed | State::Merged) => {
                Some(Preview::Merge)
            }
            KeyCode::Char('j') if s.review.state == State::Closed => Some(Preview::Reopen),
            KeyCode::Char('j') if s.review.state != State::Merged => Some(Preview::Close),
            _ => return false,
        };
        true
    }
    pub(super) fn paint(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) -> Rect {
        if let Some(text) = &self.proposal {
            let [body, dock] = Layout::vertical([
                Constraint::Min(0),
                Constraint::Length(2 + text.lines().count() as u16),
            ])
            .areas(area);
            let inner = Panel::paint(dock, "PR · Esc", true, theme, buf);
            Paragraph::new(text.as_str()).render(inner, buf);
            return body;
        }
        let Some(s) = &self.current else { return area };
        if area.height < 10 {
            return area;
        }
        self.painted.set(Some(std::time::Instant::now()));
        let details = if self.active() {
            String::new()
        } else {
            breakdown(s, l)
        };
        let [body, dock] = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(5 + details.lines().count() as u16),
        ])
        .areas(area);
        let r = &s.review;
        let badge = match r.state {
            State::Closed => l.tr("Closed", "Закрыт"),
            State::Merged => l.tr("Merged", "Слито"),
            _ => l.tr("Open", "Открыт"),
        };
        let age = s
            .cached_age
            .map(|n| format!(" · {} {n}s", l.tr("Cached", "Кэш")))
            .unwrap_or_default();
        let title = format!(
            "{} {}{} · {badge}{age} · {}",
            if s.mr { "MR" } else { "PR" },
            if s.mr { "!" } else { "#" },
            r.number,
            safe(&s.branch)
        );
        let inner = Panel::paint(dock, &title, self.active(), theme, buf);
        let summary = r.checks.summary(matches!(l, UiLang::Ru));
        let controls = if self.rx.is_some() {
            l.tr("Refreshing…", "Обновление…")
        } else {
            match r.state {
                State::Closed => l.tr("Ctrl+J Reopen", "Ctrl+J Открыть снова"),
                State::Merged => "",
                _ => l.tr(
                    "Ctrl+G Merge · Ctrl+J Close · Ctrl+W Watch · Ctrl+P Preview",
                    "Ctrl+G Слить · Ctrl+J Закрыть · Ctrl+W Следить · Ctrl+P Просмотр",
                ),
            }
        };
        let lines = if let Some(action) = self.preview {
            let method = if action == Preview::Merge {
                " · squash"
            } else {
                ""
            };
            format!(
                "{} #{} → {} · {:.7}{method} · {}\nCI: {summary}\n1 {} · 3 {}",
                action.label(l),
                r.number,
                safe(&r.base),
                r.checks.head,
                safe(&r.title),
                l.tr("Check preview", "Проверить план"),
                l.tr("Cancel", "Отмена")
            )
        } else {
            format!(
                "{}\nCI: {summary} · {}\n{details}{}",
                safe(&next(s, l)),
                if details.is_empty() {
                    safe(&r.excerpt)
                } else {
                    String::new()
                },
                if self.watch_error {
                    l.tr("CI watch unavailable", "Отслеживание CI недоступно")
                } else {
                    match self.transition {
                        Some(Transition::Passed(_)) => l.tr("CI passed", "Проверки CI прошли"),
                        Some(Transition::Failed(_)) => l.tr("CI failed", "Проверки CI не прошли"),
                        None => self.notice.as_deref().unwrap_or(controls),
                    }
                }
            )
        };
        Paragraph::new(lines)
            .style(theme.context_primary())
            .render(inner, buf);
        body
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use vibe_wt::{
        cache::observations::ReviewObservation,
        forge::ci::{Check, Rollup},
    };
    fn fixture() -> Snapshot {
        let head = "a".repeat(40);
        Snapshot {
            repository: "site/o/r".into(),
            branch: "dev".into(),
            head: head.clone(),
            mr: false,
            cached_age: None,
            details: vec![],
            review: ReviewObservation {
                number: 42,
                title: "Example".into(),
                base: "main".into(),
                state: State::Ready,
                checks: Rollup {
                    head,
                    complete: true,
                    checks: vec![Check::Passed],
                },
                excerpt: String::new(),
            },
        }
    }
    #[test]
    fn localized_next() {
        let s = fixture();
        assert_eq!(next(&s, UiLang::En), "Next: merge #42 into main");
        assert_eq!(next(&s, UiLang::Ru), "Дальше: слить #42 в main");
    }
    #[test]
    fn stale_head_refused() {
        let old = fixture();
        let mut new = fixture();
        new.head = "b".repeat(40);
        assert!(
            gate(&old, &new, Preview::Merge, UiLang::En)
                .unwrap_err()
                .contains("head changed")
        );
        new.head = old.head.clone();
        new.review.checks.complete = false;
        assert!(gate(&old, &new, Preview::Merge, UiLang::Ru).is_err());
    }

    #[test]
    fn dock_renders_localized_summary_and_cancel() {
        let mut strip = Strip {
            current: Some(fixture()),
            ..Default::default()
        };
        for (lang, expected) in [(UiLang::En, "Next: merge"), (UiLang::Ru, "Дальше: слить")]
        {
            let area = Rect::new(0, 0, 96, 16);
            let mut buf = Buffer::empty(area);
            let body = strip.paint(area, &mut buf, &Theme::default(), lang);
            assert_eq!(body.height, 11);
            let text = buf
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(text.contains(expected));
            strip.preview = Some(Preview::Merge);
            assert!(strip.handle(
                KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
                Path::new("."),
                false,
                lang
            ));
            assert!(!strip.active() && strip.rx.is_none());
        }
    }

    #[test]
    fn forge_breakdown_localized() {
        let mut s = fixture();
        s.review.checks.complete = false;
        for (state, name) in [
            (Check::Failed, "lint"),
            (Check::Running, "build"),
            (Check::Passed, "docs"),
        ] {
            s.details.push(vibe_wt::forge::ci::Detail {
                name: name.into(),
                state,
                url: None,
                summary: None,
                excerpt: None,
            });
        }
        for (lang, failed, pending) in [
            (UiLang::En, "Failing: lint", "Pending: build"),
            (UiLang::Ru, "Ошибки: lint", "В работе: build"),
        ] {
            let strip = Strip {
                current: Some(s.clone()),
                ..Default::default()
            };
            let area = Rect::new(0, 0, 96, 16);
            let mut buf = Buffer::empty(area);
            strip.paint(area, &mut buf, &Theme::default(), lang);
            let text = buf.content().iter().map(|c| c.symbol()).collect::<String>();
            assert!(text.contains(failed) && text.contains(pending) && !text.contains("docs"));
        }
    }

    #[test]
    fn layered_forge_refresh() {
        for (value, expected) in [
            ("'minimal'", Some(600)),
            ("'off'", None),
            ("0", None),
            ("31", Some(31)),
        ] {
            let mut raw = vibe_settings::loader::LayeredRaw::new();
            raw.l1 = toml::from_str(&format!("agents.git.pr_auto_refresh={value}")).unwrap();
            let prefs = preferences(raw).unwrap();
            assert_eq!(
                prefs
                    .next_poll(State::Ready, true, false, false)
                    .map(|d| d.as_secs()),
                expected
            );
        }
    }
}
