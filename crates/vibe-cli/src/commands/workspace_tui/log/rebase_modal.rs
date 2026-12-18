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
    pub fn draw(
        &self,
        area: Rect,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        keys: &live_keys::LiveKeys,
    ) {
        use ratatui_core::widgets::Widget;
        ratatui_widgets::clear::Clear.render(area, b);
        let title = format!(
            "{} {}: {} {} {} {}",
            l.tr("Rebase", "Перебазирование"),
            self.branch,
            history_ops::count(self.steps().len(), l),
            l.tr("after", "после"),
            short(&self.plan.onto_oid),
            self.onto_subject
        );
        let inner = frame(area, b, t, &title);
        if inner.is_empty() {
            return;
        }
        let mut bottom = inner.height - 1;
        line(
            inner,
            bottom,
            b,
            t.accent(),
            &render::caption(
                &format!(
                    "{}: {}",
                    keys.label("vibe.log.rebase", "action", l.tr("Space", "Пробел")),
                    l.tr(
                        "pick → reword → squash → fixup → edit → drop",
                        "взять → изменить → объединить → добавить → правка → удалить"
                    )
                ),
                t,
            ),
        );
        if let Some(msg) = &self.editing {
            bottom = bottom.saturating_sub(1);
            line(
                inner,
                bottom,
                b,
                t.selection(),
                &format!(
                    "{}: {}_",
                    l.tr("Message", "Сообщение"),
                    msg.replace('\n', " / ")
                ),
            );
        }
        if let Some(p) = &self.cached_preview {
            let warnings = history_ops::warnings(&p.safety, l);
            if !warnings.is_empty() {
                let n = warnings.len().min(bottom.saturating_sub(5) as usize);
                bottom = bottom.saturating_sub(n as u16 + 1);
                line(
                    inner,
                    bottom,
                    b,
                    t.danger(),
                    l.tr("Warnings:", "Предупреждения:"),
                );
                for (i, w) in warnings.iter().take(n).enumerate() {
                    line(
                        inner,
                        bottom + 1 + i as u16,
                        b,
                        t.warning(),
                        &render::caption(w, t),
                    );
                }
            }
        }
        let body = Rect {
            height: bottom,
            ..inner
        };
        let (left, right) = if area.width >= 100 {
            render::split(body, body.width / 2)
        } else {
            let height = bottom / 2;
            (
                Rect { height, ..body },
                Rect {
                    y: body.y + height,
                    height: bottom - height,
                    ..body
                },
            )
        };
        line(left, 0, b, t.accent(), l.tr("Plan:", "План:"));
        let limit = left.height.saturating_sub(1) as usize;
        let start = (self.cursor + 1).saturating_sub(limit);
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
            if !(start..start + limit).contains(&i) {
                continue;
            }
            let (cursor, style) = if i == self.cursor {
                (">", t.selection())
            } else {
                (" ", t.text())
            };
            let row = format!("{cursor} {sign}[{}] {badge} {description}", i + 1);
            line(
                left,
                (i - start + 1) as u16,
                b,
                style,
                &ellipsize(&render::caption(&row, t), left.width, t),
            );
        }
        if let Some(p) = &self.cached_preview {
            let mut result = vec![];
            for s in &p.steps {
                if let Some(msg) = &s.resulting_subject {
                    if matches!(s.action, Squash | Fixup) {
                        result.pop();
                    }
                    result.push(msg.as_str());
                }
            }
            line(
                right,
                0,
                b,
                t.accent(),
                &format!(
                    "{}: {}",
                    l.tr("Result", "Итог"),
                    history_ops::count(result.len(), l)
                ),
            );
            let mut rows = result
                .into_iter()
                .map(|msg| (msg, t.text()))
                .collect::<Vec<_>>();
            if !dropped.is_empty() {
                rows.push((l.tr("Dropped:", "Удалены:"), t.danger()));
                rows.extend(dropped.iter().map(|s| (s.as_str(), t.danger())));
            }
            for (i, (msg, style)) in rows
                .into_iter()
                .skip(self.preview_offset)
                .take(right.height.saturating_sub(1) as usize)
                .enumerate()
            {
                line(
                    right,
                    i as u16 + 1,
                    b,
                    style,
                    &ellipsize(msg, right.width, t),
                );
            }
        } else if self.error {
            line(
                right,
                0,
                b,
                t.danger(),
                l.tr(
                    "Invalid plan - check messages and fold order",
                    "Проверьте сообщения и порядок объединения",
                ),
            );
        } else {
            line(
                right,
                0,
                b,
                t.dim(),
                l.tr("Result: preview pending", "Итог: нужен просмотр"),
            );
        }
    }
}
