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
pub(crate) fn banner(s: &InteractiveRebaseState, l: UiLang, commit: bool) -> String {
    let (label, i) = match s.phase {
        HaltedConflict => (
            if commit {
                l.tr(
                    "Interactive rebase halted",
                    "Интерактивное перебазирование остановлено",
                )
            } else {
                l.tr("Rebase halted on conflict", "Конфликт при перебазировании")
            },
            s.next_index,
        ),
        HaltedEdit => (
            l.tr(
                "Interactive rebase halted for edit",
                "Перебазирование остановлено для правки",
            ),
            s.next_index.saturating_sub(1),
        ),
        Finalizing | RestoringShelf => {
            return l
                .tr(
                    "Interactive rebase finalizing — recovery required (F2: Recover)",
                    "Завершение перебазирования — требуется восстановление (F2)",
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
    let oid = s.steps.get(i).map_or("?", |x| short(&x.oid));
    format!(
        "{label} · {} {} {} {} · {oid} · F2: {}",
        l.tr("step", "шаг"),
        i.saturating_add(1).min(s.steps.len()),
        l.tr("of", "из"),
        s.steps.len(),
        l.tr("Continue / Abort", "Продолжить / Прервать")
    )
}

pub(super) struct RebaseEditorModal {
    plan: RebasePlan,
    branch: String,
    messages: Vec<String>,
    cursor: usize,
    editing: Option<String>,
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
    pub fn rows(&self, l: UiLang, height: usize) -> (Vec<String>, usize) {
        let mut rows = vec![format!("{} → {}", self.branch, short(&self.plan.onto_oid))];
        let limit = (height / 3).max(1);
        let start = (self.cursor + 1).saturating_sub(limit);
        for (i, s) in self.steps().iter().enumerate().skip(start).take(limit) {
            let badge = match s.action {
                Pick => l.tr("pick", "взять"),
                Reword => l.tr("reword", "изменить"),
                Squash => l.tr("squash", "объединить"),
                Fixup => l.tr("fixup", "добавить"),
                Edit => l.tr("edit", "правка"),
                Drop => l.tr("drop", "удалить"),
            };
            let msg = s.new_message.as_ref().unwrap_or(&self.messages[i]);
            rows.push(format!(
                "[{}] {badge} {} {}",
                i + 1,
                short(&s.oid),
                msg.lines().next().unwrap_or_default()
            ));
        }
        if let Some(msg) = &self.editing {
            rows.push(format!(
                "{}: {}_",
                l.tr("Message", "Сообщение"),
                msg.replace('\n', " / ")
            ));
        }
        rows.push(
            l.tr(
                "Space: action · Alt+Up/Down: move · m: message · PgUp/PgDn: results",
                "Пробел: действие · Alt+↑/↓: сдвиг · m: текст · PgUp/PgDn: итог",
            )
            .into(),
        );
        rows.push(l.tr("Result Preview", "Результат").into());
        if let Some(p) = &self.cached_preview {
            rows.extend(history_ops::warnings(&p.safety, l));
            let mut result = vec![];
            for s in &p.steps {
                if let Some(msg) = &s.resulting_subject {
                    if matches!(s.action, Squash | Fixup) {
                        result.pop();
                    }
                    result.push(msg.clone());
                }
            }
            rows.extend(result.into_iter().skip(self.preview_offset));
        } else if self.error {
            rows.push(
                l.tr(
                    "Invalid plan — check messages and fold order",
                    "Проверьте сообщения и порядок объединения",
                )
                .into(),
            );
        } else {
            rows.push(l.tr("Tab: preview", "Tab: просмотр").into());
        }
        (rows, self.cursor - start + 1)
    }
}
