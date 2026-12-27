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
    start: Option<u32>,
    originals: std::collections::BTreeMap<String, String>,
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
fn snapshot(root: &Path, path: &str) -> Option<String> {
    use std::io::Read;
    let file = root.join(path);
    if !file.symlink_metadata().ok()?.is_file() || !file.canonicalize().ok()?.starts_with(root) {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(2_000_001)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() <= 2_000_000).then_some(text)
}
impl ViewState {
    pub(super) fn refresh_notes(&mut self, stage: &Stage, id: &SetMember) {
        if let Some(root) = local(stage, id) {
            self.remap_notes(&root);
        }
    }
    fn remap_notes(&mut self, root: &Path) {
        for (path, before) in &mut self.interaction.originals {
            let after = snapshot(root, path).unwrap_or_default();
            if after == *before {
                continue;
            }
            let old: Vec<_> = before.lines().collect();
            let new: Vec<_> = after.lines().collect();
            for note in self.notes.values_mut().filter(|n| n.file_path == *path) {
                note.refresh(&old, &new);
            }
            *before = after;
        }
    }

    pub(super) fn refresh(&mut self, stage: &Stage, id: &SetMember) {
        let Some(root) = local(stage, id) else { return };
        let base = choice(&root, false)
            .map(|c| c.targets[0].2.clone())
            .unwrap_or_else(|| "HEAD".into());
        self.load_diff(&root, &base, stage.ru);
    }
    fn load_diff(&mut self, root: &Path, base: &str, ru: bool) {
        self.remap_notes(root);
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
        let range = matches!(action, Action::Range(..));
        if matches!(action, Action::Note(..) | Action::Range(..)) {
            self.refresh_notes(stage, id);
        }
        let ui = &mut self.interaction;
        match action {
            Action::Note(path, line) | Action::Range(path, line) => {
                if line > 0
                    && !ui.originals.contains_key(&path)
                    && let Some(text) = local(stage, id).and_then(|root| snapshot(&root, &path))
                {
                    ui.originals.insert(path.clone(), text);
                }
                ui.start = range.then_some(line);
                let end = if range {
                    line.saturating_add(1).min(
                        ui.originals
                            .get(&path)
                            .map_or(line, |s| s.lines().count() as u32)
                            .max(line),
                    )
                } else {
                    line
                };
                ui.draft = Some((path, end, String::new()));
            }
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
        if let Some((path, mut line, mut body)) = ui.draft.take() {
            match k {
                K::Esc => return true,
                K::Up if ui.start.is_some() => line = line.saturating_sub(1).max(ui.start.unwrap()),
                K::Down
                    if ui.start.is_some()
                        && ui
                            .originals
                            .get(&path)
                            .is_some_and(|s| s.lines().count() > line as usize) =>
                {
                    line += 1
                }
                K::Backspace => {
                    body.pop();
                }
                K::Char(c) if !c.is_control() && body.len() < 4096 => body.push(c),
                K::Enter if !body.trim().is_empty() => {
                    let file = &mut self.files[self.index];
                    let quote = if line == 0 {
                        None
                    } else {
                        let start = ui.start.unwrap_or(line);
                        ui.originals.get(&path).map(|s| {
                            s.lines()
                                .skip((start - 1) as usize)
                                .take((line - start + 1) as usize)
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                    };
                    let key = format!("desk-{now}-{}", self.notes.len());
                    let note = Comment {
                        id: key.clone(),
                        worktree_id: row.owner.workspace.worktree_id.clone(),
                        file_path: path,
                        line_number: line,
                        start_line: ui.start,
                        outdated: false,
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
                        file.annotation = if line == file.line && ui.start.is_none() {
                            body
                        } else {
                            String::new()
                        };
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
            let line = match (self.start, *line) {
                (_, 0) => l.tr("file", "файл").to_string(),
                (Some(n), end) => format!("{n}-{end} ↑↓"),
                (_, n) => n.to_string(),
            };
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
