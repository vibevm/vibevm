#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use RebaseAction::*;
use RebasePhase::*;
use vibe_wt::{WtError, WtResult, replay_core::*};

pub(crate) fn owned(
    root: &Path,
    s: InteractiveRebaseState,
) -> WtResult<Option<InteractiveRebaseState>> {
    let canonical = |p: &Path| {
        p.canonicalize().map_err(|e| WtError::MergePrecondition {
            reason: e.to_string(),
        })
    };
    Ok((canonical(root)? == canonical(&s.worktree_path)?).then_some(s))
}
pub(crate) fn halted(s: &InteractiveRebaseState) -> bool {
    matches!(s.phase, HaltedEdit | HaltedConflict)
}
pub(super) fn halt_index(s: &InteractiveRebaseState) -> Option<usize> {
    match s.phase {
        HaltedConflict => Some(s.next_index),
        HaltedEdit => s.next_index.checked_sub(1),
        _ => None,
    }
}
pub(super) fn marker(s: &InteractiveRebaseState, oid: &str, ascii: bool) -> &'static str {
    let Some(i) = s.steps.iter().position(|x| x.oid == oid) else {
        return " ";
    };
    if Some(i) == halt_index(s) {
        "!"
    } else if i < s.next_index {
        if ascii { "+" } else { "✓" }
    } else if ascii {
        "."
    } else {
        "·"
    }
}
pub(crate) fn banner(s: &InteractiveRebaseState, l: UiLang, _commit: bool) -> String {
    banner_with_subject(s, l, None)
}
pub(crate) fn banner_with_subject(
    s: &InteractiveRebaseState,
    l: UiLang,
    subject: Option<&str>,
) -> String {
    let label = match s.phase {
        HaltedConflict => l.tr("Rebase halted", "Перебазирование остановлено"),
        HaltedEdit => l.tr(
            "Rebase halted for edit",
            "Перебазирование остановлено для правки",
        ),
        Finalizing | RestoringShelf => {
            return l
                .tr(
                    "Rebase was interrupted while finishing · F2: recover",
                    "Перебазирование прервано при завершении · F2: восстановить",
                )
                .into();
        }
        _ => {
            return l
                .tr(
                    "Interrupted interactive rebase — run Recover (F2)",
                    "Перебазирование прервано — запустите восстановление (F2)",
                )
                .into();
        }
    };
    let i = halt_index(s).unwrap_or_default();
    let oid = subject
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| s.steps.get(i).map_or("?", |x| short(&x.oid)));
    format!(
        "{label} · {} {} {} {}: {oid} · F2: {}",
        l.tr("step", "шаг"),
        i.saturating_add(1).min(s.steps.len()),
        l.tr("of", "из"),
        s.steps.len(),
        l.tr("continue / abort", "продолжить / прервать")
    )
}

pub(super) struct RebaseEditorModal {
    pub onto_subject: String,
    plan: RebasePlan,
    branch: String,
    messages: Vec<String>,
    cursor: usize,
    pub(super) editing: Option<String>,
    pub preview_rev: u64,
    pub cached_preview: Option<RebasePreview>,
    pub error: bool,
    preview_offset: usize,
}
impl RebaseEditorModal {
    pub fn new(
        onto_oid: String,
        branch: String,
        steps: Vec<RebaseStep>,
        mut messages: Vec<String>,
    ) -> Self {
        messages.resize(steps.len(), String::new());
        Self {
            onto_subject: String::new(),
            plan: RebasePlan {
                onto_oid,
                steps,
                allow_pushed: false,
            },
            branch,
            messages,
            cursor: 0,
            editing: None,
            preview_rev: 0,
            cached_preview: None,
            error: false,
            preview_offset: 0,
        }
    }
    pub fn steps(&self) -> &[RebaseStep] {
        &self.plan.steps
    }
    fn invalidate(&mut self) {
        self.preview_rev += 1;
        self.cached_preview = None;
        self.error = false;
        self.preview_offset = 0;
    }
    pub fn preview(&self) -> Request {
        Request::PreviewRebase {
            preview_rev: self.preview_rev,
            plan: self.plan.clone(),
        }
    }
    pub fn key(&mut self, k: KeyEvent) -> Option<Request> {
        if self.steps().is_empty() {
            return None;
        }
        let i = self.cursor;
        if let Some(value) = &mut self.editing {
            if k.code == K::Enter {
                self.plan.steps[i].new_message = self.editing.take();
            } else {
                modals::edit(value, k);
            }
            self.invalidate();
            return None;
        }
        let len = self.steps().len();
        let action = match (k.code, k.modifiers) {
            (K::Char('s'), M::CONTROL) => {
                return Some(Request::InspectRewriteSafety(history_ops::Rewrite::Start(
                    self.plan.clone(),
                    self.branch.clone(),
                    self.preview_rev,
                )));
            }
            (K::Tab, M::NONE) => return Some(self.preview()),
            (K::PageUp | K::PageDown, _) => {
                self.preview_offset = input::moved(self.preview_offset, k.code, 5, len);
                return None;
            }
            (K::Up | K::Down, M::NONE) => {
                self.cursor = input::moved(i, k.code, 1, len);
                return None;
            }
            (K::Up | K::Down, M::SHIFT | M::ALT) | (K::Char('K' | 'J'), _) => {
                let up = matches!(k.code, K::Up | K::Char('K'));
                self.cursor = if up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(len - 1)
                };
                self.plan.steps.swap(i, self.cursor);
                self.messages.swap(i, self.cursor);
                self.invalidate();
                return None;
            }
            (K::Char('m'), M::NONE) if matches!(self.steps()[i].action, Reword | Squash) => {
                self.editing = Some(
                    self.steps()[i]
                        .new_message
                        .clone()
                        .unwrap_or_else(|| self.messages[i].clone()),
                );
                self.invalidate();
                return None;
            }
            (K::Enter | K::Char(' ' | 'a'), M::NONE) => match self.steps()[i].action {
                Pick => Reword,
                Reword => Squash,
                Squash => Fixup,
                Fixup => Edit,
                Edit => Drop,
                Drop => Pick,
            },
            (K::Char('p'), M::NONE) => Pick,
            (K::Char('r'), M::NONE) => Reword,
            (K::Char('s'), M::NONE) => Squash,
            (K::Char('f'), M::NONE) => Fixup,
            (K::Char('e'), M::NONE) => Edit,
            (K::Char('d'), M::NONE) => Drop,
            _ => return None,
        };
        self.plan.steps[i].new_message = (action == Reword).then(|| self.messages[i].clone());
        self.plan.steps[i].action = action;
        self.invalidate();
        None
    }
    pub(super) fn content(
        &self,
        l: UiLang,
        keys: &live_keys::LiveKeys,
        width: u16,
        height: u16,
    ) -> (String, Vec<(String, bool)>, String, String) {
        let title = format!(
            "{} {}: {} {} {} {}",
            l.tr("Rebase", "Перебазирование"),
            self.branch,
            history_ops::count(self.steps().len(), l),
            l.tr("after", "после"),
            short(&self.plan.onto_oid),
            self.onto_subject
        );
        let mut plan = vec![];
        let mut dropped = vec![];
        for (i, s) in self.steps().iter().enumerate() {
            let badge = match s.action {
                Pick => l.tr("pick", "взять"),
                Reword => l.tr("reword", "изменить"),
                Squash => l.tr("squash", "объединить"),
                Fixup => l.tr("fixup", "добавить"),
                Edit => l.tr("edit", "правка"),
                Drop => l.tr("drop", "удалить"),
            };
            let msg = s.new_message.as_ref().unwrap_or(&self.messages[i]);
            let description = format!(
                "{} {}",
                short(&s.oid),
                msg.lines().next().unwrap_or_default()
            );
            let sign = if s.action == Drop {
                dropped.push(description.clone());
                "× "
            } else {
                ""
            };
            plan.push((
                format!("{sign}[{}] {badge} {description}", i + 1),
                i == self.cursor,
            ));
        }
        let mut result = vec![];
        let mut notes = vec![];
        if let Some(p) = &self.cached_preview {
            for s in &p.steps {
                if let Some(msg) = &s.resulting_subject {
                    if matches!(s.action, Squash | Fixup) {
                        result.pop();
                    }
                    result.push(msg.clone());
                }
            }
            let count = history_ops::count(result.len(), l);
            if !dropped.is_empty() {
                result.push(l.tr("Dropped:", "Удалены:").into());
                result.extend(dropped);
            }
            result = result.into_iter().skip(self.preview_offset).collect();
            result.insert(0, format!("{}: {count}", l.tr("Result", "Итог")));
            let warnings = history_ops::warnings(&p.safety, l);
            if !warnings.is_empty() {
                notes.push(l.tr("Warnings:", "Предупреждения:").to_owned());
                notes.extend(warnings);
            }
        } else if self.error {
            notes.push(
                l.tr(
                    "Invalid plan - check messages and fold order",
                    "Проверьте сообщения и порядок объединения",
                )
                .into(),
            );
        } else {
            result.push(
                l.tr("Result: preview pending", "Итог: нужен просмотр")
                    .into(),
            );
        }
        let limit = usize::from(height.saturating_sub(10))
            .saturating_sub(notes.len())
            .max(2);
        let side = width >= 100;
        let visible = if side { limit } else { (limit / 2).max(1) };
        let start = (self.cursor + 1).saturating_sub(visible);
        let mut rows = vec![(l.tr("Plan:", "План:").to_owned(), false)];
        rows.extend(plan.into_iter().skip(start).take(visible));
        if side {
            let col = usize::from(width.min(114) - 10) / 2;
            for (i, item) in result.into_iter().take(visible + 1).enumerate() {
                if rows.len() <= i {
                    rows.push((String::new(), false));
                }
                let text = &mut rows[i].0;
                *text = system::wrap::truncate_tail(
                    text,
                    col,
                    crate::commands::tree::tui::theme::Tier::T3,
                );
                let gap = col + 2 - ratatui_core::text::Line::raw(text.as_str()).width();
                text.push_str(&" ".repeat(gap));
                text.push_str(&item);
            }
        } else {
            rows.extend(result.into_iter().take(visible + 2).map(|s| (s, false)));
        }
        let help = if let Some(msg) = &self.editing {
            format!(
                "{}: {}_",
                l.tr("Message", "Сообщение"),
                msg.replace('\n', " / ")
            )
        } else {
            format!(
                "{}: {}",
                keys.label("vibe.log.rebase", "action", l.tr("Space", "Пробел")),
                l.tr(
                    "pick → reword → squash → fixup → edit → drop",
                    "взять → изменить → объединить → добавить → правка → удалить"
                )
            )
        };
        (title, rows, notes.join("\n"), help)
    }
}
