#![deny(unsafe_code)]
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
    pub(super) mode: ResetMode,
    pub yes: bool,
    allow: bool,
    offset: usize,
    branch: String,
    preview: Vec<RebasePreviewStep>,
    target_subject: String,
    pub(super) leaving: Vec<String>,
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
            branch: String::new(),
            preview: vec![],
            target_subject: String::new(),
            leaving: vec![],
        }
    }
    pub(super) fn blocked(&self) -> bool {
        self.safety
            .as_ref()
            .is_some_and(|s| s.sibling_conflict.is_some())
    }
    pub(super) fn has_warnings(&self) -> bool {
        self.safety
            .as_ref()
            .is_some_and(|s| !warnings(s, UiLang::En).is_empty())
    }
    pub(super) fn has_checkbox(&self) -> bool {
        !self.blocked() && self.pushed()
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
    pub fn rows(&self, l: UiLang, height: usize) -> (Vec<String>, Vec<usize>, String) {
        let mut breaks = Vec::new();
        let mut rows = vec![];
        if let Some(c) = self
            .safety
            .as_ref()
            .and_then(|s| s.sibling_conflict.as_ref())
        {
            let place = c.place_badge.as_deref().unwrap_or("?");
            let branch = c.branch.trim_start_matches("refs/heads/");
            let reset = matches!(self.op, Reset(_));
            let (title, action, ru) = if reset {
                (
                    l.tr("Cannot reset branch", "Нельзя сбросить ветку"),
                    "resetting",
                    "сброс",
                )
            } else {
                (
                    l.tr("Cannot rewrite branch", "Нельзя переписать ветку"),
                    "rewriting",
                    "перезапись",
                )
            };
            rows.push(l.tr(&format!("{branch} is also open in {place} — {action} it here would change that worktree."),&format!("Ветка {branch} также открыта в {place} — {ru} здесь изменит то рабочее дерево.")).into());
            rows.push(
                l.tr(
                    &format!("Do it in {place}, or switch {place} to another branch."),
                    &format!("Сделайте это в {place} или переключите {place} на другую ветку."),
                )
                .into(),
            );
            rows.push(l.tr("[ Close ]", "[ Закрыть ]").into());
            return (rows, vec![2], title.into());
        }
        let branch = self.branch.trim_start_matches("refs/heads/");
        let label: String = match &self.op {
            Reset(id) => {
                let branch = self
                    .safety
                    .as_ref()
                    .and_then(|s| s.current_branch.as_deref())
                    .unwrap_or("HEAD");
                rows.push(format!(
                    "{} {branch} {} {}{}?",
                    l.tr("Reset", "Сбросить"),
                    l.tr("to", "до"),
                    short(id),
                    if self.target_subject.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", self.target_subject)
                    }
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
                breaks.push(rows.len());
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
                let target = &self.target_subject;
                rows.push(
                    l.tr(
                        &format!("Abort interactive rebase on {branch}?"),
                        &format!("Прервать интерактивное перебазирование {branch}?"),
                    )
                    .into(),
                );
                breaks.push(rows.len());
                rows.push(l.tr(&format!("Returns {branch} to {target} and discards in-progress rebase changes."), &format!("Возвращает {branch} к {target} и отбрасывает изменения перебазирования.")).into());
                breaks.push(rows.len());
                rows.push(
                    l.tr(
                        "Not reversible with Ctrl+Z (your original branch commit is preserved).",
                        "Ctrl+Z не отменит это действие (исходный коммит ветки сохранён).",
                    )
                    .into(),
                );
                l.tr("Abort rebase", "Прервать перебазирование").into()
            }
            _ => l.tr("Start rebase", "Начать перебазирование").into(),
        };
        if let Some(plan) = &self.plan {
            let mut list = vec![];
            let mut dropped = vec![];
            for step in &self.preview {
                let item = format!("{} {}", short(&step.source_oid), step.subject);
                if matches!(self.op, Start(..)) {
                    if let Some(subject) = &step.resulting_subject {
                        if matches!(step.action, RebaseAction::Squash | RebaseAction::Fixup) {
                            list.pop();
                        }
                        list.push(format!("  {subject}"));
                    } else {
                        dropped.push(format!("{}: {item}", l.tr("Dropped", "Удалено")));
                    }
                } else if step.action != RebaseAction::Pick {
                    list.push(format!("  {item}"));
                }
            }
            match &self.op {
                Start(..) => rows.push(format!(
                    "{} {branch}: {} → {}",
                    l.tr("Rebase", "Перебазировать"),
                    count(plan.steps.len(), l),
                    list.len()
                )),
                DropSelected(_) => {
                    let what = if list.len() == 1 {
                        list.remove(0).trim().to_owned()
                    } else {
                        count(list.len(), l)
                    };
                    rows.push(format!(
                        "{} {what} {} {branch}?",
                        l.tr("Drop", "Удалить"),
                        l.tr("from", "из")
                    ));
                }
                Squash(_) => rows.push(format!(
                    "{} {} {}?",
                    l.tr("Squash", "Объединить"),
                    count(list.len(), l),
                    l.tr("into one", "в один")
                )),
                _ => {}
            }
            breaks.push(rows.len());
            rows.extend(list);
            rows.extend(dropped);
            if matches!(self.op, Squash(_) | Reword(_))
                && let Some(msg) = plan.steps.iter().find_map(|s| s.new_message.as_deref())
            {
                rows.push(format!(
                    "{}: {}",
                    l.tr("Message", "Сообщение"),
                    msg.lines().next().unwrap_or_default()
                ));
                rows.extend(msg.lines().skip(1).map(|s| format!("  {s}")));
            }
        }
        if let Some(s) = &self.safety {
            breaks.push(rows.len());
            let room = height.saturating_sub(rows.len() + 3);
            rows.extend(warnings(s, l).into_iter().skip(self.offset).take(room));
            rows.push(
                l.tr("Reversible with Ctrl+Z", "Можно отменить через Ctrl+Z.")
                    .into(),
            );
            breaks.push(rows.len());
            if self.has_checkbox() {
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
        let reason = if !self.enabled() {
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
        breaks.push(rows.len() - 1);
        breaks.retain(|&i| i > 0 && i < rows.len());
        breaks.dedup();
        (rows, breaks, title)
    }
}

fn resolve_place(repo: &RepoContext, s: &mut RewriteSafetyReport) {
    let Some(c) = &mut s.sibling_conflict else {
        return;
    };
    let path = c
        .worktree_path
        .canonicalize()
        .unwrap_or_else(|_| c.worktree_path.clone());
    let same = |p: &Path| p.canonicalize().is_ok_and(|p| p == path);
    c.place_badge = vibe_wt::family::FamilyStore::new(&repo.git_common_dir)
        .read()
        .ok()
        .and_then(|doc| {
            doc.places
                .values()
                .find(|p| same(Path::new(&p.path)))
                .map(|p| p.id.clone())
        })
        .or_else(|| {
            repo.list_worktrees()
                .ok()?
                .first()
                .filter(|w| same(&w.path))
                .map(|_| "wt0".into())
        })
        .or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()));
}
fn review(repo: &RepoContext, op: Rewrite, plan: RebasePlan, mut p: RebasePreview) -> Reply {
    resolve_place(repo, &mut p.safety);
    let mut modal = HistoryDangerModal::new(op, Some(p.safety), Some(plan));
    modal.preview = p.steps;
    modal.branch = p.branch;
    Reply::Danger(modal)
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
            let mut s = inspect_rewrite_safety(&repo, root, id)?;
            resolve_place(&repo, &mut s);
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
            return Ok(review(&repo, op.clone(), plan.clone(), p));
        }
        Reword(id) | Interactive(id) => std::slice::from_ref(id),
        DropSelected(ids) | Squash(ids) => ids.as_slice(),
        Abort => {
            let Some(state) = worker::session(root)?.filter(rebase_modal::halted) else {
                return Ok(invalid());
            };
            let mut modal = HistoryDangerModal::new(op, None, None);
            modal.branch = state.branch;
            modal.target_subject = format!(
                "{} {}",
                short(&state.before_oid),
                worker::commit_subject(&repo, &state.before_oid)?
            );
            return Ok(Reply::Danger(modal));
        }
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
    let preview = preview_interactive_rebase(root, &plan)?;
    Ok(review(&repo, op, plan, preview))
}
