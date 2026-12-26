#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{Request, Stage, links};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use vibe_agents::review::comments::{Comment, Side, Source};

#[derive(Default)]
pub(super) struct Interaction {
    draft: Option<(String, u32, String)>,
    choice: Option<Choice>,
    notice: String,
}
struct Choice {
    merge: bool,
    source: String,
    targets: Vec<(String, PathBuf, String)>,
    index: usize,
}
fn git(root: &Path, args: &[&str]) -> Option<String> {
    if !root.is_absolute() {
        return None;
    }
    let mut guarded = vec![
        "--no-pager",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
    ];
    guarded.extend_from_slice(args);
    let out =
        vibe_wt::git::run_git_with_timeout(root, &guarded, Duration::from_secs(30), &[], None)
            .ok()?;
    (out.success && out.stdout.len() <= 2_000_000).then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches('\n')
            .to_owned()
    })
}
fn local(stage: &Stage, id: &SetMember) -> Option<PathBuf> {
    let session = stage.sessions.get(id)?;
    if !session.local {
        return None;
    }
    let root = session.root.canonicalize().ok()?;
    root.join(".git").exists().then_some(root)
}
fn choice(root: &Path, merge: bool) -> Option<Choice> {
    let source = git(root, &["rev-parse", "HEAD"])?;
    let mut targets = Vec::new();
    let list = git(root, &["worktree", "list", "--porcelain", "-z"])?;
    for block in list.split("\0\0") {
        let mut lines = block.split('\0');
        let Some(path) = lines.next().and_then(|s| s.strip_prefix("worktree ")) else {
            continue;
        };
        let Some(head) = lines.next().and_then(|s| s.strip_prefix("HEAD ")) else {
            continue;
        };
        let Some(branch) = lines
            .next()
            .and_then(|s| s.strip_prefix("branch refs/heads/"))
        else {
            continue;
        };
        if Path::new(path) != root {
            targets.push((branch.into(), path.into(), head.into()));
        }
    }
    (!targets.is_empty()).then_some(Choice {
        merge,
        source,
        targets,
        index: 0,
    })
}
fn changes(root: &Path, base: &str) -> Option<Vec<Change>> {
    let diff = git(
        root,
        &[
            "-c",
            "core.quotePath=false",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            base,
            "--",
        ],
    )?;
    let mut files = Vec::new();
    for block in diff.split("\ndiff --git ") {
        let mut lines = block.lines();
        let Some(path) = lines.find_map(|s| s.strip_prefix("+++ b/")) else {
            continue;
        };
        let path = path.trim_end_matches('\t');
        let diff: Vec<_> = lines.map(String::from).collect();
        let line = diff
            .first()
            .and_then(|s| s.split_once(" +"))
            .and_then(|(_, s)| s.split([',', ' ']).next()?.parse::<u32>().ok())
            .unwrap_or(1);
        let offset = diff
            .iter()
            .skip(1)
            .take_while(|s| !s.starts_with('+'))
            .filter(|s| s.starts_with(' '))
            .count();
        files.push(Change {
            path: path.into(),
            line: line.saturating_add(offset as u32).max(1),
            diff,
            ..Default::default()
        });
    }
    Some(files)
}
impl ViewState {
    pub(super) fn refresh(&mut self, stage: &Stage, id: &SetMember) {
        let Some(root) = local(stage, id) else { return };
        let base = choice(&root, false)
            .map(|c| c.targets[0].2.clone())
            .unwrap_or_else(|| "HEAD".into());
        self.load_diff(&root, &base, stage.ru);
    }
    fn load_diff(&mut self, root: &Path, base: &str, ru: bool) {
        self.index = 0;
        let result = changes(root, base);
        self.interaction.notice = if result.is_none() {
            if ru {
                "Сравнение недоступно"
            } else {
                "Diff unavailable"
            }
        } else {
            ""
        }
        .into();
        self.files = result.unwrap_or_default();
    }
    pub(super) fn consume(&mut self, stage: &mut Stage, id: &SetMember) {
        let Some(action) = self.request.take() else {
            return;
        };
        let ui = &mut self.interaction;
        match action {
            Action::Note(path, line) => ui.draft = Some((path, line.max(1), String::new())),
            Action::Open(path) => {
                let Some(path) = local(stage, id).and_then(|root| {
                    root.join(path)
                        .canonicalize()
                        .ok()
                        .filter(|p| p.starts_with(root) && p.is_file())
                }) else {
                    ui.notice = if stage.ru {
                        "Файл недоступен"
                    } else {
                        "File unavailable"
                    }
                    .into();
                    return;
                };
                stage
                    .requests
                    .push_back(Request::Navigate(links::Target::Editor {
                        path,
                        line: self.files[self.index].line as usize,
                        column: 1,
                        return_slot: stage.layout.view.focus,
                    }));
            }
            Action::MergeReview | Action::Compare => {
                ui.choice = local(stage, id)
                    .and_then(|root| choice(&root, matches!(action, Action::MergeReview)));
                if ui.choice.is_none() {
                    ui.notice = if stage.ru {
                        "Нет другого рабочего дерева"
                    } else {
                        "No other worktree"
                    }
                    .into();
                }
            }
        }
    }
    pub(super) fn interact(
        &mut self,
        stage: &Stage,
        id: &SetMember,
        row: &AgentStatusRecord,
        k: K,
        now: u64,
    ) -> bool {
        let ui = &mut self.interaction;
        ui.notice.clear();
        if let Some((path, line, mut body)) = ui.draft.take() {
            match k {
                K::Esc => return true,
                K::Backspace => {
                    body.pop();
                }
                K::Char(c) if !c.is_control() && body.len() < 4096 => body.push(c),
                K::Enter if !body.trim().is_empty() => {
                    let file = &mut self.files[self.index];
                    let quote = file
                        .diff
                        .iter()
                        .find_map(|s| s.strip_prefix('+'))
                        .map(String::from);
                    let key = format!("desk-{now}-{}", self.notes.len());
                    let note = Comment {
                        id: key.clone(),
                        worktree_id: row.owner.workspace.worktree_id.clone(),
                        file_path: path,
                        line_number: line,
                        start_line: None,
                        body: body.clone(),
                        created_at: now as f64,
                        updated_at: None,
                        sent_at: None,
                        selected_text: quote,
                        source: Some(Source::Diff),
                        side: Side::Modified,
                        scope: None,
                        old_path: None,
                        diff_identity: None,
                        unstaged_diff_content_id: None,
                    };
                    if note.valid() {
                        self.notes.insert(key, note);
                        file.annotation = body;
                    }
                    return true;
                }
                _ => {}
            }
            ui.draft = Some((path, line, body));
            return true;
        }
        let Some(mut c) = ui.choice.take() else {
            return false;
        };
        match k {
            K::Esc => return true,
            K::Up => c.index = c.index.saturating_sub(1),
            K::Down => c.index = (c.index + 1).min(c.targets.len() - 1),
            K::Enter => {
                let Some(root) = local(stage, id) else {
                    return true;
                };
                let (branch, target, head) = &c.targets[c.index];
                if !c.merge {
                    self.load_diff(&root, head, stage.ru);
                    self.changes = true;
                    return true;
                }
                // Confirm only the reviewed commit and target. Never commit dirty work or resolve conflicts here.
                let clean = |path: &Path| {
                    git(path, &["status", "--porcelain"]).is_some_and(|s| s.is_empty())
                };
                let ok = row.attention_state == AttentionState::Review
                    && clean(&root)
                    && clean(target)
                    && git(&root, &["rev-parse", "HEAD"]).as_ref() == Some(&c.source)
                    && git(target, &["rev-parse", "HEAD"]).as_ref() == Some(head)
                    && git(target, &["branch", "--show-current"]).as_ref() == Some(branch)
                    && git(target, &["merge", "--ff-only", "--no-edit", &c.source]).is_some();
                ui.notice = match (ok, stage.ru) {
                    (true, true) => "Слияние выполнено",
                    (true, false) => "Merged",
                    (false, true) => "Слияние невозможно: проверьте изменения и ветки",
                    _ => "Merge blocked: check changes and fast-forward eligibility",
                }
                .into();
                return true;
            }
            _ => {}
        }
        ui.choice = Some(c);
        true
    }
}
impl Interaction {
    pub(super) fn hint(&self, l: UiLang) -> String {
        if let Some((path, line, text)) = &self.draft {
            return format!("{path}:{line} · Enter / Esc · {text}_");
        }
        if let Some(c) = &self.choice {
            let action = if c.merge {
                l.tr("Merge into", "Слить в")
            } else {
                l.tr("Compare with", "Сравнить с")
            };
            return format!("{action} {} · ↑↓ · Enter / Esc", c.targets[c.index].0);
        }
        self.notice.clone()
    }
}

#[test]
fn unavailable_diff_is_localized() {
    let dir = tempfile::tempdir().unwrap();
    let mut view = ViewState::default();
    for (ru, notice) in [(true, "Сравнение недоступно"), (false, "Diff unavailable")]
    {
        view.load_diff(dir.path(), "HEAD", ru);
        assert_eq!(view.interaction.notice, notice);
    }
}
