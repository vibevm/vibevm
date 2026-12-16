specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ResetMode::*;
use Rewrite::*;
use vibe_wt::{RepoContext, WtResult, git_client::ResetMode, replay_core::*};

#[derive(Clone)]
pub(super) enum Rewrite {
    Reset(String),
    DropSelected(Vec<String>),
    Reword(String),
    Squash(Vec<String>),
    Interactive(String),
    Start(RebasePlan, String, u64),
    Abort,
}
pub(super) fn count(n: usize, l: UiLang) -> String {
    let ru = match (n % 100, n % 10) {
        (11..=14, _) => "коммитов",
        (_, 1) => "коммит",
        (_, 2..=4) => "коммита",
        _ => "коммитов",
    };
    format!(
        "{} {}",
        render::format_thousands(n),
        l.tr(if n == 1 { "commit" } else { "commits" }, ru)
    )
}
pub(super) fn warnings(s: &RewriteSafetyReport, l: UiLang) -> Vec<String> {
    let mut rows = vec![];
    if let Some(c) = &s.sibling_conflict {
        rows.push(format!(
            "{}: {} {} · {}",
            l.tr("Blocked by sibling worktree", "Блокирует соседнее дерево"),
            c.place_badge.as_deref().unwrap_or_default(),
            c.branch,
            c.worktree_path.display()
        ));
        rows.push(if matches!(l, UiLang::En) {
            c.reason.clone()
        } else {
            l.tr("", "Конфликт владения веткой в другом рабочем дереве")
                .into()
        });
    }
    if s.needs_force_push {
        for name in &s.pushed_refs {
            rows.push(format!(
                "{} {} — {}",
                l.tr("Pushed to", "Отправлено в"),
                name.strip_prefix("refs/remotes/").unwrap_or(name),
                l.tr(
                    "a force push will be needed",
                    "потребуется принудительная отправка"
                )
            ));
        }
    }
    for c in &s.child_branches {
        let branch = c.branch.strip_prefix("refs/heads/").unwrap_or(&c.branch);
        let place = c
            .place_badge
            .as_ref()
            .map(|b| format!(" ({b})"))
            .unwrap_or_default();
        rows.push(format!(
            "{}: {branch}{place} — {}",
            l.tr("Based on it", "Основана на ней"),
            l.tr("will need alignment", "потребуется выравнивание")
        ));
    }
    rows
}

pub(super) struct HistoryDangerModal {
    pub op: Rewrite,
    pub safety: Option<RewriteSafetyReport>,
    plan: Option<RebasePlan>,
    mode: ResetMode,
    pub yes: bool,
    allow: bool,
    offset: usize,
    target_subject: String,
    leaving: Vec<String>,
}
impl HistoryDangerModal {
    pub fn new(op: Rewrite, safety: Option<RewriteSafetyReport>, plan: Option<RebasePlan>) -> Self {
        Self {
            op,
            safety,
            plan,
            mode: Mixed,
            yes: false,
            allow: false,
            offset: 0,
            target_subject: String::new(),
            leaving: vec![],
        }
    }
    fn blocked(&self) -> bool {
        self.safety
            .as_ref()
            .is_some_and(|s| s.sibling_conflict.is_some())
    }
    fn pushed(&self) -> bool {
        self.safety.as_ref().is_some_and(|s| s.needs_force_push)
    }
    pub fn enabled(&self) -> bool {
        !self.blocked() && (!self.pushed() || self.allow)
    }
    pub fn key(&mut self, k: K) {
        if matches!(k, K::PageUp | K::PageDown) {
            self.offset = input::moved(
                self.offset,
                k,
                1,
                self.safety
                    .as_ref()
                    .map_or(0, |s| warnings(s, UiLang::En).len()),
            );
            return;
        }
        if self.blocked() {
            return;
        }
        match k {
            K::Right => self.yes = self.enabled(),
            K::Left => self.yes = false,
            K::Char(' ') if self.pushed() => {
                self.allow = !self.allow;
                self.yes = false;
            }
            _ if matches!(self.op, Reset(_)) => {
                self.mode = match k {
                    K::Char('1' | 's') => Soft,
                    K::Char('2' | 'm') => Mixed,
                    K::Char('3' | 'h') => Hard,
                    K::Up => match self.mode {
                        Soft => Hard,
                        Mixed => Soft,
                        Hard => Mixed,
                    },
                    K::Tab | K::Down => match self.mode {
                        Soft => Mixed,
                        Mixed => Hard,
                        Hard => Soft,
                    },
                    _ => return,
                };
                self.yes = false;
            }
            _ => {}
        }
    }
    pub fn request(&self) -> Option<Request> {
        if !self.yes || !self.enabled() {
            return None;
        }
        if matches!(self.op, Abort) {
            return Some(Request::AbortRebase);
        }
        let safety = self.safety.clone()?;
        if let Reset(oid) = &self.op {
            return Some(Request::Reset(
                oid.clone(),
                self.mode.clone(),
                self.allow,
                safety,
            ));
        }
        let mut plan = self.plan.clone()?;
        plan.allow_pushed = self.allow;
        Some(Request::StartRebase(plan, safety))
    }
    pub fn rows(&self, l: UiLang, height: usize) -> (Vec<String>, usize, String) {
        let mut rows = vec![];
        let label: String = match &self.op {
            Reset(id) => {
                let branch = self
                    .safety
                    .as_ref()
                    .and_then(|s| s.current_branch.as_deref())
                    .unwrap_or("HEAD");
                rows.push(format!(
                    "{} {branch} {} {} {}?",
                    l.tr("Reset", "Сбросить"),
                    l.tr("to", "до"),
                    short(id),
                    self.target_subject
                ));
                let n = self.leaving.len();
                let verb = l.tr(
                    if n == 1 {
                        "leaves the branch"
                    } else {
                        "leave the branch"
                    },
                    if n % 10 == 1 && n % 100 != 11 {
                        "покидает ветку"
                    } else {
                        "покидают ветку"
                    },
                );
                let summary = if n == 0 {
                    String::new()
                } else {
                    format!(": {}", self.leaving.join(", "))
                };
                rows.push(format!("{} {verb}{summary}", count(n, l)));
                let radio = |mode| if self.mode == mode { "(•)" } else { "( )" };
                rows.push(format!(
                    "{} Soft  {} Mixed  {} Hard",
                    radio(Soft),
                    radio(Mixed),
                    radio(Hard)
                ));
                rows.push(
                    match self.mode {
                        Soft => l.tr(
                            "Soft: keep staged and working changes",
                            "Мягкий: сохранить индекс и рабочие изменения",
                        ),
                        Mixed => l.tr(
                            "Mixed: unstage, keep working changes",
                            "Смешанный: сбросить индекс, сохранить рабочие изменения",
                        ),
                        Hard => l.tr(
                            "Hard: working changes are saved to a shelf for undo",
                            "Жёсткий: сбросить дерево; сохранить изменения на полке для отмены",
                        ),
                    }
                    .into(),
                );
                l.tr("Reset branch", "Сбросить ветку").into()
            }
            DropSelected(ids) if ids.len() == 1 => l.tr("Drop commit", "Удалить коммит").into(),
            DropSelected(ids) => format!("{} {}", l.tr("Drop", "Удалить"), count(ids.len(), l)),
            Squash(ids) => format!("{} {}", l.tr("Squash", "Объединить"), count(ids.len(), l)),
            Reword(_) => l.tr("Reword commit", "Изменить сообщение").into(),
            Abort => {
                rows.push(
                    l.tr(
                        "Discard rebase progress and return to the original branch tip?",
                        "Отбросить ход перебазирования и вернуться к исходной вершине ветки?",
                    )
                    .into(),
                );
                l.tr("Abort rebase", "Прервать перебазирование").into()
            }
            _ => l.tr("Start rebase", "Начать перебазирование").into(),
        };
        if let Some(plan) = &self.plan {
            rows.push(format!(
                "{} {} · {}",
                l.tr("Replay onto", "Перенести на"),
                short(&plan.onto_oid),
                count(plan.steps.len(), l)
            ));
            let targets = plan
                .steps
                .iter()
                .filter(|x| x.action != RebaseAction::Pick)
                .map(|x| short(&x.oid))
                .collect::<Vec<_>>();
            if !targets.is_empty() {
                rows.push(targets.join(", "));
            }
        }
        if let Some(s) = &self.safety {
            let room = height.saturating_sub(rows.len() + 3);
            rows.extend(warnings(s, l).into_iter().skip(self.offset).take(room));
            rows.push(
                l.tr(
                    "Reversible with Ctrl+Z / vwt undo",
                    "Можно отменить через Ctrl+Z / vwt undo.",
                )
                .into(),
            );
            if self.pushed() && !self.blocked() {
                rows.push(format!(
                    "[{}] {}",
                    if self.allow { "x" } else { " " },
                    l.tr(
                        "I understand a force push will be needed",
                        "Я понимаю, что потребуется принудительная отправка"
                    )
                ));
            }
        }
        rows.truncate(height.saturating_sub(1));
        let reason = if self.blocked() {
            l.tr(
                " — blocked by sibling worktree",
                " — блокирует соседнее дерево",
            )
        } else if !self.enabled() {
            l.tr(
                " — confirm force push above to enable",
                " — подтвердите принудительную отправку выше",
            )
        } else {
            ""
        };
        rows.push(format!("[ {label} ]{reason}"));
        let title = if matches!(self.op, Start(..)) {
            l.tr("Interactive rebase", "Интерактивное перебазирование")
                .into()
        } else {
            label
        };
        let selected = rows.len() - 1;
        (rows, selected, title)
    }
}

fn invalid() -> Reply {
    Reply::Error(
        "Select a linear range on this branch with a parent",
        "Выберите линейный участок этой ветки с родительским коммитом",
    )
}
// Walk HEAD itself, never the filtered or partially streamed table.
pub(super) fn prepare(root: &Path, op: Rewrite, message: Option<String>) -> WtResult<Reply> {
    let repo = RepoContext::discover(root)?;
    let ids = match &op {
        Reset(id) => {
            let s = inspect_rewrite_safety(&repo, root, id)?;
            let subject = worker::commit_subject(&repo, id)?;
            let mut leaving = vec![];
            for oid in &s.affected_oids {
                leaving.push(format!(
                    "{} {}",
                    short(oid),
                    worker::commit_subject(&repo, oid)?
                ));
            }
            let mut modal = HistoryDangerModal::new(op, Some(s), None);
            modal.target_subject = subject;
            modal.leaving = leaving;
            return Ok(Reply::Danger(modal));
        }
        Start(plan, branch, _) => {
            let p = preview_interactive_rebase(root, plan)?;
            if p.branch != *branch
                || p.safety.affected_oids.len() != plan.steps.len()
                || !plan
                    .steps
                    .iter()
                    .all(|x| p.safety.affected_oids.contains(&x.oid))
            {
                return Ok(invalid());
            }
            return Ok(Reply::Danger(HistoryDangerModal::new(
                op.clone(),
                Some(p.safety),
                Some(plan.clone()),
            )));
        }
        Reword(id) | Interactive(id) => std::slice::from_ref(id),
        DropSelected(ids) | Squash(ids) => ids.as_slice(),
        Abort => return Ok(invalid()),
    };
    let Some(first) = ids.first() else {
        return Ok(invalid());
    };
    let onto = if matches!(op, Interactive(_)) {
        first.clone()
    } else {
        let meta = read_commit_meta(&repo, first)?;
        let [parent] = meta.parents.as_slice() else {
            return Ok(invalid());
        };
        parent.clone()
    };
    let safety = inspect_rewrite_safety(&repo, root, &onto)?;
    let Some(branch) = safety.current_branch.clone() else {
        return Ok(invalid());
    };
    let mut prev = &onto;
    let mut steps = vec![];
    let mut msgs = vec![];
    let mut found = 0;
    for id in safety.affected_oids.iter().rev() {
        let meta = read_commit_meta(&repo, id)?;
        if meta.parents.len() != 1 || meta.parents[0] != *prev {
            return Ok(invalid());
        }
        prev = id;
        let mut step = RebaseStep {
            oid: id.clone(),
            action: RebaseAction::Pick,
            new_message: None,
        };
        if !matches!(op, Interactive(_)) && ids.contains(id) {
            step.action = match &op {
                DropSelected(_) => RebaseAction::Drop,
                Squash(_) if steps.len() != found => return Ok(invalid()),
                Squash(_) if found > 0 => RebaseAction::Fixup,
                _ => {
                    step.new_message = message.clone();
                    RebaseAction::Reword
                }
            };
            found += 1;
        }
        steps.push(step);
        msgs.push(meta.message.trim_end().to_owned());
    }
    if steps.is_empty() || prev != &safety.head_oid {
        return Ok(invalid());
    }
    if matches!(op, Interactive(_)) {
        let subject = worker::commit_subject(&repo, &onto)?;
        let mut editor = rebase_modal::RebaseEditorModal::new(onto, branch, steps, msgs);
        editor.onto_subject = subject;
        return Ok(Reply::Editor(editor));
    }
    if found != ids.len() {
        return Ok(invalid());
    }
    if matches!(op, Reword(_) | Squash(_)) && message.is_none() {
        return Ok(Reply::Message(op, msgs[..found].join("\n\n")));
    }
    let plan = RebasePlan {
        onto_oid: onto,
        steps,
        allow_pushed: false,
    };
    Ok(Reply::Danger(HistoryDangerModal::new(
        op,
        Some(safety),
        Some(plan),
    )))
}
