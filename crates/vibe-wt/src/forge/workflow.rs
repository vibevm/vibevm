#![deny(unsafe_code)]
use super::{ForgeError as E, ci::Rollup};
use std::{collections::HashSet, io::Read, path::Path};
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum State {
    #[default]
    Absent,
    Closed,
    Merged,
    Conflicting,
    ReviewRequired,
    ChecksFailing,
    AutoMergeActive,
    Ready,
    Blocked,
    Pending,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Resolve,
    CompleteMerge,
    Stage,
    Commit,
    Push,
    ForceWithLease,
    Pull,
    FastForward,
    Sync,
    Rebase,
    Fetch,
    Publish,
    Create,
    PushAndCreate,
    Fix,
    Merge,
    Schedule,
}
#[derive(Default)]
pub struct Status<'a> {
    pub branch: &'a str,
    pub remote: &'a str,
    pub base: &'a str,
    pub base_ref: &'a str,
    pub review: u64,
    pub state: State,
    pub ahead: u32,
    pub behind: u32,
    pub warnings: u32,
    pub conflicts: bool,
    pub paused_merge: bool,
    pub busy: bool,
    pub loading: bool,
    pub staged: bool,
    pub message: bool,
    pub unstaged: bool,
    pub upstream: bool,
    pub rewritten: bool,
    pub whitespace_twins: bool,
    pub create: bool,
    pub auto_merge: bool,
    pub stack_blocked: bool,
    pub checks: Option<&'a Rollup>,
    pub head: &'a str,
}
pub struct Next {
    pub action: Option<Action>,
    pub line: String,
    pub menu: Vec<Action>,
    pub counts: (u32, u32, u32),
}
impl Status<'_> {
    pub fn next(&self, ru: bool) -> Next {
        use Action::*;
        let mut menu = vec![];
        let b = self.branch;
        let r = self.remote;
        let base = self.base;
        let n = self.review;
        if !b.is_empty()
            && !r.is_empty()
            && !self.busy
            && !self.loading
            && !self.conflicts
            && !self.paused_merge
        {
            if self.upstream || n > 0 {
                menu.extend([Push, ForceWithLease]);
                if self.upstream && !self.rewritten {
                    menu.push(Pull);
                    if self.ahead == 0 {
                        menu.push(FastForward)
                    }
                    menu.push(Sync)
                }
            }
            if !self.staged
                && !self.unstaged
                && ["refs/remotes/", "remotes/"].iter().any(|pre| {
                    self.base_ref
                        .strip_prefix(pre)
                        .is_some_and(|s| s.contains('/'))
                })
            {
                menu.push(Rebase)
            }
            menu.push(Fetch);
            if !self.upstream && n == 0 {
                menu.push(Publish)
            }
        }
        let step = if self.conflicts {
            Ok((Resolve, "resolve local conflicts", "разрешить конфликты"))
        } else if self.paused_merge {
            Ok((CompleteMerge, "complete merge", "завершить слияние"))
        } else if self.busy {
            Err((
                "Rebase in progress — finish it",
                "Идёт перебазирование — завершите его",
            ))
        } else if b.is_empty() {
            Err((
                "HEAD is detached — choose a branch",
                "HEAD отсоединён — выберите ветку",
            ))
        } else if self.staged && self.message {
            Ok((Commit, "commit staged changes", "создать коммит"))
        } else if self.unstaged {
            Ok((Stage, "stage changes", "добавить изменения"))
        } else if self.staged {
            Err(("Enter a commit message", "Введите сообщение коммита"))
        } else if self.loading {
            Err(("Loading status", "Загрузка состояния"))
        } else if self.state == State::Merged {
            Err(("Already merged", "Уже слито"))
        } else if r.is_empty() {
            Err(("Choose a push target", "Выберите удалённую ветку"))
        } else if self.rewritten && (self.upstream || n > 0) {
            Ok((ForceWithLease, "push with lease", "отправить с проверкой"))
        } else if self.behind > 0 && (self.ahead == 0 || self.whitespace_twins) {
            Ok((Pull, "pull", "получить изменения"))
        } else if self.behind > 0 {
            Ok((Sync, "sync", "синхронизировать"))
        } else if !self.upstream || self.ahead > 0 {
            if self.create && n == 0 && !base.is_empty() {
                Ok((PushAndCreate, "push and open PR", "отправить и открыть PR"))
            } else if !self.upstream && n == 0 {
                Ok((Publish, "publish branch", "опубликовать ветку"))
            } else {
                Ok((Push, "", ""))
            }
        } else {
            match self.state {
                State::Absent | State::Closed if self.create && !base.is_empty() => {
                    Ok((Create, "", ""))
                }
                State::Absent | State::Closed => Err(("Nothing to commit", "Нечего коммитить")),
                State::Conflicting => Ok((
                    Resolve,
                    "resolve review conflicts",
                    "разрешить конфликты PR",
                )),
                State::ReviewRequired => Err(("Review required", "Требуется проверка")),
                State::ChecksFailing => Ok((Fix, "Fix", "Исправить")),
                State::AutoMergeActive if self.auto_merge => {
                    Err(("Auto-merge active", "Автослияние включено"))
                }
                State::Pending if self.auto_merge && !self.stack_blocked => {
                    Ok((Schedule, "Merge after checks", "Слить после проверок"))
                }
                State::Ready if n > 0 && !base.is_empty() && !self.stack_blocked => match self
                    .checks
                    .cloned()
                    .unwrap_or_default()
                    .gate(self.head, self.head, ru)
                {
                    Ok(()) => Ok((Merge, "", "")),
                    Err(line) => {
                        return Next {
                            action: None,
                            line,
                            menu,
                            counts: (self.ahead, self.behind, self.warnings),
                        };
                    }
                },
                _ => Err(("Merge blocked", "Слияние заблокировано")),
            }
        };
        let (action, line) = match step {
            Err((en, rus)) => (None, if ru { rus } else { en }.to_string()),
            Ok((a, en, rus)) => {
                let text = match (a, ru) {
                    (Push, false) => format!("push branch {b} to {r}"),
                    (Push, true) => format!("отправить ветку {b} в {r}"),
                    (Create, false) => format!("open PR into {base}"),
                    (Create, true) => format!("открыть PR в {base}"),
                    (Merge, false) => format!("merge #{n} into {base}"),
                    (Merge, true) => format!("слить #{n} в {base}"),
                    (_, true) => rus.into(),
                    _ => en.into(),
                };
                (
                    Some(a),
                    format!("{}: {text}", if ru { "Дальше" } else { "Next" }),
                )
            }
        };
        Next {
            action,
            line,
            menu,
            counts: (self.ahead, self.behind, self.warnings),
        }
    }
}
/// Read only known template locations; reject symlinks at every component.
pub fn template(root: &Path, relative: &str) -> Result<String, E> {
    let name = relative.to_ascii_lowercase();
    let allowed = ["", ".github/", ".gitea/", ".azuredevops/", "docs/"]
        .iter()
        .any(|prefix| name == format!("{prefix}pull_request_template.md"))
        || name
            .strip_prefix(".gitlab/merge_request_templates/")
            .is_some_and(|f| super::segment(f) && f.ends_with(".md"));
    if !allowed {
        return Err(E::Invalid);
    }
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        let meta = path.symlink_metadata().map_err(|_| E::NotFound)?;
        if meta.is_symlink() || (!meta.is_dir() && !meta.is_file()) {
            return Err(E::Invalid);
        }
    }
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|_| E::Invalid)?
        .take(65537)
        .read_to_string(&mut text)
        .map_err(|_| E::Invalid)?;
    if text.len() > 65536 {
        return Err(E::Invalid);
    }
    Ok(text)
}
pub fn preflight(head: &str, base: &str, title: &str, existing: bool) -> Result<(), E> {
    if existing {
        return Err(E::Conflict);
    }
    if head == base
        || [head, base].iter().any(|s| {
            s.is_empty()
                || s.starts_with('-')
                || s.contains("..")
                || s.contains([' ', ':', '\\', '~', '^', '?', '*', '['])
                || s.chars().any(char::is_control)
        })
        || title.trim().is_empty()
        || title.chars().any(char::is_control)
    {
        return Err(E::Invalid);
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    Read,
    Action,
    Rewrite,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Allow,
    Ask { always: bool },
    Deny,
}
#[derive(Default)]
pub struct Gate {
    grants: HashSet<(String, String)>,
    pub reads: bool,
}
impl Gate {
    pub fn decide(&mut self, agent: &str, repo: &str, class: Class, key: Option<char>) -> Decision {
        if agent.is_empty() || repo.is_empty() {
            return Decision::Deny;
        }
        if class == Class::Read {
            return if self.reads {
                Decision::Allow
            } else {
                Decision::Deny
            };
        }
        let id = (agent.to_owned(), repo.to_owned());
        let always = class == Class::Action;
        if always && self.grants.contains(&id) {
            return Decision::Allow;
        }
        match key {
            Some('1') => Decision::Allow,
            Some('2') if always => {
                self.grants.insert(id);
                Decision::Allow
            }
            Some('3' | '\n' | '\r' | '\x1b') => Decision::Deny,
            _ => Decision::Ask { always },
        }
    }
    pub fn revoke(&mut self, agent: &str, repo: &str) {
        self.grants.remove(&(agent.into(), repo.into()));
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Retarget(u64, String),
    Merge(u64, String),
}
pub fn stack(base: &str, chain: &[(u64, &str, &str)]) -> Result<Vec<Step>, E> {
    let mut steps = vec![];
    let mut parent = base;
    let mut ids = HashSet::new();
    let mut heads = HashSet::from([base]);
    for &(id, head, target) in chain {
        preflight(head, target, "stack", false)?;
        if target != parent || id == 0 || !ids.insert(id) || !heads.insert(head) {
            return Err(E::Invalid);
        }
        if parent != base {
            steps.push(Step::Retarget(id, base.into()))
        }
        steps.push(Step::Merge(id, base.into()));
        parent = head
    }
    Ok(steps)
}
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    SignIn,
    Sync,
    Resolve,
    WaitForLock,
    InspectHook,
    Protected,
    Retry,
    Inspect,
}
pub fn recover(stderr: &str) -> Recovery {
    let s = stderr.to_ascii_lowercase();
    for (pattern, r) in [
        ("authentication", Recovery::SignIn),
        ("permission denied", Recovery::SignIn),
        ("non-fast-forward", Recovery::Sync),
        ("fetch first", Recovery::Sync),
        ("conflict", Recovery::Resolve),
        ("index.lock", Recovery::WaitForLock),
        ("hook", Recovery::InspectHook),
        ("[remote rejected]", Recovery::Protected),
        ("timed out", Recovery::Retry),
    ] {
        if s.contains(pattern) {
            return r;
        }
    }
    Recovery::Inspect
}
#[derive(Debug, Eq, PartialEq)]
pub enum Attention {
    Ci,
    Pr,
}
impl Attention {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Ci => "ci",
            Self::Pr => "pr",
        }
    }
}

/// The same event is routed to the owner log and inbox, never to the composer.
#[derive(Default)]
pub struct Watch {
    seen: HashSet<(String, String, String)>,
}
pub struct Event {
    pub kind: Attention,
    pub owner: String,
    pub notify: bool,
    pub text: String,
}
impl Watch {
    pub fn outcome(
        &mut self,
        review: &str,
        owner: &str,
        run: &str,
        checks: &Rollup,
        log: Option<&[u8]>,
    ) -> Option<Event> {
        let failed = match checks.state() {
            super::ci::Check::Passed => false,
            super::ci::Check::Failed
                if !checks
                    .checks
                    .iter()
                    .any(|c| matches!(c, super::ci::Check::Queued | super::ci::Check::Running)) =>
            {
                true
            }
            _ => return None,
        };
        if !self.seen.insert((review.into(), "ci".into(), run.into())) {
            return None;
        }
        let mut text = checks.summary(false);
        if failed && let Some(log) = log {
            text.push_str("\n");
            text.push_str(&super::ci::excerpt(log))
        }
        Some(Event {
            kind: Attention::Ci,
            owner: owner.into(),
            notify: failed,
            text,
        })
    }
    pub fn review(
        &mut self,
        review: &str,
        owner: &str,
        id: &str,
        text: &str,
        opt_in: bool,
    ) -> Option<Event> {
        self.seen
            .insert((review.into(), "pr".into(), id.into()))
            .then(|| Event {
                kind: Attention::Pr,
                owner: owner.into(),
                notify: opt_in,
                text: text.to_owned(),
            })
    }
}
#[derive(Clone, Copy, Debug)]
pub enum Operation {
    Read,
    Edit,
    Create,
    Push,
    Approve,
    Merge,
    Schedule,
    ForcePush,
    Delete,
    Rewrite,
}
impl Operation {
    pub fn class(self) -> Class {
        match self {
            Self::Read => Class::Read,
            Self::Edit | Self::Create | Self::Push => Class::Action,
            _ => Class::Rewrite,
        }
    }
}
impl Gate {
    pub fn dispatch<T>(
        &mut self,
        agent: &str,
        repo: &str,
        operation: Operation,
        key: Option<char>,
        audit: impl FnOnce(Operation, Decision),
        call: impl FnOnce() -> T,
    ) -> Result<T, Decision> {
        let decision = self.decide(agent, repo, operation.class(), key);
        audit(operation, decision);
        if decision == Decision::Allow {
            Ok(call())
        } else {
            Err(decision)
        }
    }
}
/// A plan cannot authorize a later head. Observe again after each retarget.
pub fn run_stack(
    plan: &[Step],
    mut observe: impl FnMut(u64) -> Result<(String, String, Rollup), String>,
    mut perform: impl FnMut(&Step, Option<&str>) -> Result<(), String>,
) -> Result<(), String> {
    for step in plan {
        match step {
            Step::Retarget(..) => perform(step, None)?,
            Step::Merge(id, _) => {
                let (expected, current, rollup) = observe(*id)?;
                rollup.gate(&expected, &current, false)?;
                perform(step, Some(&expected))?
            }
        }
    }
    Ok(())
}
#[derive(Debug, PartialEq, Eq)]
pub enum RemoteOperation {
    Push,
    Pull,
    Fetch,
    Publish,
    ForkSync,
    Commit,
}
pub struct Handoff {
    pub operation: RemoteOperation,
    pub recovery: Recovery,
    pub message: String,
}
pub fn handoff(operation: RemoteOperation, stderr: &str, prompt: &str) -> Handoff {
    let bounded = &stderr[stderr.ceil_char_boundary(stderr.len().saturating_sub(65536))..];
    let recovery = recover(bounded);
    let excerpt = super::ci::excerpt(bounded.as_bytes());
    let message = format!("{prompt}\n{operation:?}: {recovery:?}\n{excerpt}");
    Handoff {
        operation,
        recovery,
        message,
    }
}
