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
        "{n} {}",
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
        rows.push(
            l.tr(
                "Already pushed — force push with lease will be required.",
                "Уже опубликовано — потребуется защищённая принудительная отправка.",
            )
            .into(),
        );
        rows.extend(s.pushed_refs.iter().map(|name| {
            name.strip_prefix("refs/remotes/")
                .unwrap_or(name)
                .to_owned()
        }));
    }
    if !s.child_branches.is_empty() {
        rows.push(
            l.tr(
                "Child branches will need alignment; sibling worktrees are not modified.",
                "Дочерние ветки потребуют выравнивания; соседние деревья не изменятся.",
            )
            .into(),
        );
        for c in &s.child_branches {
            let branch = c.branch.strip_prefix("refs/heads/").unwrap_or(&c.branch);
            rows.push(match &c.place_badge {
                Some(b) => format!("{branch} ({b})"),
                None => branch.to_owned(),
            });
        }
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
    fn enabled(&self) -> bool {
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
                    K::Tab => match self.mode {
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
    pub fn rows(&self, l: UiLang, height: usize) -> (Vec<String>, usize) {
        let mut rows = vec![];
        let label: String = match &self.op {
            Reset(id) => {
                rows.push(format!("{} {}", l.tr("Reset to", "Сброс до"), short(id)));
                rows.push(
                    l.tr(
                        "Tab: 1 Soft / 2 Mixed / 3 Hard",
                        "Tab: 1 Мягкий / 2 Смешанный / 3 Жёсткий",
                    )
                    .into(),
                );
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
                            "Hard: reset working tree; save dirty changes to shelf for undo",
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
            rows.push(format!(
                "{} · {}",
                s.current_branch.as_deref().unwrap_or("HEAD"),
                short(&s.head_oid)
            ));
            let room = height.saturating_sub(rows.len() + 3);
            rows.extend(warnings(s, l).into_iter().skip(self.offset).take(room));
            rows.push(
                l.tr(
                    "A backup ref is saved; reversible with Ctrl+Z / vwt undo.",
                    "Сохранится резервная ссылка; отмена: Ctrl+Z / vwt undo.",
                )
                .into(),
            );
            if self.pushed() && !self.blocked() {
                rows.push(format!(
                    "[{}] {}",
                    if self.allow { "x" } else { " " },
                    l.tr(
                        "Space: accept force push",
                        "Пробел: согласен на принудительную отправку"
                    )
                ));
            }
        }
        rows.truncate(height.saturating_sub(1));
        let cancel = l.tr("[ Cancel ]", "[ Отмена ]");
        rows.push(if !self.enabled() {
            cancel.into()
        } else if self.yes {
            format!("{cancel}   > [ {label} ]")
        } else {
            format!("> {cancel}    [ {label} ]")
        });
        let selected = rows.len() - 1;
        (rows, selected)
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
            return Ok(Reply::Danger(HistoryDangerModal::new(op, Some(s), None)));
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
        return Ok(Reply::Editor(rebase_modal::RebaseEditorModal::new(
            onto, branch, steps, msgs,
        )));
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
