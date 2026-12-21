#![deny(unsafe_code)]
use super::*;
use vibe_wt::{RepoContext, WtError, WtResult, git_client as git};

pub(super) fn mode(common: &Path) -> WtResult<CommitMode> {
    let env = vibe_wt::WtEnv::from_process();
    let file = env
        .vibe_settings
        .or_else(|| env.home.map(|p| p.join(".vibe")))
        .map(|p| p.join("settings.toml"))
        .unwrap_or_default();
    Ok(vibe_wt::config::resolve_git_settings(common, &file)?.commit_mode)
}
impl Snapshot {
    pub(super) fn stage_paths(&self, reverse: bool, include_new: bool) -> Vec<String> {
        let conflicts = conflict_paths(&self.repo);
        self.repo
            .changes
            .entries
            .iter()
            .filter(|e| {
                !e.is_dir
                    && !conflicts.contains(e.rel_path.as_str())
                    && if reverse {
                        e.staged
                    } else {
                        e.unstaged || include_new && e.kind == ChangeKind::Untracked
                    }
            })
            .map(|e| e.rel_path.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    fn files(&self, paths: &[String], reverse: bool) -> StageRequest {
        let mut names: BTreeSet<_> = paths.iter().cloned().collect();
        for entry in &self.repo.changes.entries {
            if entry.kind == ChangeKind::Renamed
                && entry.staged == reverse
                && names.contains(&entry.rel_path)
                && let Some(old) = &entry.old_path
            {
                names.insert(old.clone());
            }
        }
        StageRequest {
            reverse,
            count: paths.len(),
            selections: names
                .into_iter()
                .map(|path| StageSelection {
                    path,
                    ..Default::default()
                })
                .collect(),
            expected: None,
        }
    }
}
pub(crate) struct StageRequest {
    pub reverse: bool,
    pub count: usize,
    pub selections: Vec<StageSelection>,
    expected: Option<Arc<(Vec<u8>, Vec<u8>)>>,
}
impl StageRequest {
    pub(super) fn run(self, root: &Path) -> WtResult<Reply> {
        if let Some(expected) = self.expected {
            let repo = RepoContext::discover(root)?;
            let path = &self.selections[0].path;
            let pair = if self.reverse {
                DiffPair::HeadIndex
            } else {
                DiffPair::IndexDisk
            };
            let snapshot = git::inspect_repo_snapshot(root)?;
            let (a, b, _) = pairs::read(
                pair,
                &repo,
                root,
                snapshot.head_oid.as_deref(),
                None,
                path,
                git::RAW_HUNK_HARD_BYTES,
            )?;
            if expected.0 != a || expected.1 != b {
                return Err(WtError::MergePrecondition {
                    reason: "Diff changed; refresh before staging".into(),
                });
            }
        }
        if self.reverse {
            git::unstage_selection(root, &self.selections)?;
        } else {
            git::stage_selection(root, &self.selections)?;
        }
        Ok(Reply::Staged)
    }
    pub(super) fn text(&self, l: UiLang) -> (&'static str, &'static str, Vec<String>) {
        let title = if self.reverse {
            l.tr("Unstage all", "Всё из индекса")
        } else {
            l.tr("Stage all", "Всё в индекс")
        };
        (
            title,
            title,
            vec![
                format!("{}: {}", l.tr("Files", "Файлов"), self.count),
                l.tr("Conflicts excluded", "Без конфликтов").into(),
            ],
        )
    }
}
#[derive(Debug)]
pub(crate) struct Counts {
    pub files: usize,
    pub hunks: usize,
    pub lists: usize,
    pub listed: usize,
    pub target: CommitMode,
}
impl Counts {
    pub(super) fn load(root: &Path) -> WtResult<Self> {
        let s = load(root)?;
        let repo = RepoContext::discover(root)?;
        let paths = s.stage_paths(true, false);
        let mut hunks = 0;
        for e in &s.repo.changes.entries {
            if !e.staged
                || paths.binary_search(&e.rel_path).is_err()
                || e.is_submodule
                || e.is_symlink
            {
                continue;
            }
            let (a, b, h) = pairs::read(
                DiffPair::HeadIndex,
                &repo,
                root,
                s.repo.head_oid.as_deref(),
                e.old_path.as_deref(),
                &e.rel_path,
                git::RAW_HUNK_HARD_BYTES,
            )?;
            if !a.contains(&0) && !b.contains(&0) {
                hunks += h.len();
            }
        }
        let listed = s
            .lists
            .lists
            .iter()
            .flat_map(|l| &l.paths)
            .collect::<BTreeSet<_>>()
            .len();
        Ok(Self {
            files: paths.len(),
            hunks,
            lists: s.lists.lists.len(),
            listed,
            target: if s.mode == CommitMode::Staging {
                CommitMode::Changelists
            } else {
                CommitMode::Staging
            },
        })
    }
    pub(super) fn text(&self, l: UiLang) -> (&'static str, &'static str, Vec<String>) {
        let title = if self.target == CommitMode::Staging {
            l.tr("Switch to staging", "Перейти на индекс")
        } else {
            l.tr("Switch to changelists", "Перейти на списки")
        };
        (
            title,
            l.tr("Switch", "Переключить"),
            vec![
                format!(
                    "{}: {} · {}: {}",
                    l.tr("Staged files", "Файлов в индексе"),
                    self.files,
                    l.tr("Hunks", "Кусков"),
                    self.hunks
                ),
                format!(
                    "{}: {} · {}: {}",
                    l.tr("Changelists", "Списков"),
                    self.lists,
                    l.tr("Files", "Файлов"),
                    self.listed
                ),
                if self.target == CommitMode::Staging {
                    l.tr("Changelists will be hidden until you switch back; the index will not change.", "Списки скроются, пока не вернётесь; индекс не изменится.")
                } else {
                    l.tr(r#"Staged hunks will be marked "staged"; committing a changelist will not unstage them."#, "Куски из индекса будут помечены «в индексе»; коммит списка их не снимет.")
                }.into(),
                l.tr(
                    "Mode changes only for this repository.",
                    "Режим сменится только в этом репозитории.",
                )
                .into(),
            ],
        )
    }
}
impl CommitScreenState {
    pub(super) fn staging(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| s.mode == CommitMode::Staging)
    }
    pub(super) fn dispatch_index(&mut self, cmd: Command, selector: bool, l: UiLang) {
        if self.refuse_mutation(selector, l) {
            return;
        }
        self.busy = true;
        self.notice = None;
        self.busy_visible = false;
        self.busy_since = Some(std::time::Instant::now());
        self.enqueue(cmd);
    }
    pub(in crate::commands::workspace_tui) fn refresh_settings(&mut self) {
        if let Some(root) = self.root.clone() {
            self.activate(root);
        }
    }
    pub(super) fn stage_all(&mut self, reverse: bool, selector: bool, l: UiLang) {
        let Some(s) = &self.snapshot else {
            return;
        };
        let paths = s.stage_paths(reverse, true);
        if paths.is_empty() {
            self.notice = Some(
                l.tr("No matching changes", "Нет подходящих изменений")
                    .into(),
            );
            return;
        }
        self.danger(DangerAction::Stage(s.files(&paths, reverse)), selector, l);
    }
    pub(super) fn stage_row(&mut self, row: &Row, selector: bool, l: UiLang) {
        if row.pair == DiffPair::HeadDisk || row.paths.is_empty() {
            return;
        }
        let request = self
            .snapshot
            .as_ref()
            .unwrap()
            .files(&row.paths, row.pair == DiffPair::HeadIndex);
        self.dispatch_index(Command::Stage(request), selector, l);
    }
    pub(super) fn stage_items(&mut self, items: Vec<DiffItem>, selector: bool, l: UiLang) {
        let Some((path, hunks)) = self.selectable_hunks() else {
            return;
        };
        let Some(key) = self.diff_key.as_ref() else {
            return;
        };
        if key.pair == DiffPair::HeadDisk || self.current_diff_key().as_ref() != Some(key) {
            return;
        }
        if self
            .snapshot
            .as_ref()
            .unwrap()
            .repo
            .changes
            .entries
            .iter()
            .any(|e| e.rel_path == path && e.old_path.is_some() && key.pair == DiffPair::HeadIndex)
        {
            self.notice = Some(
                l.tr("Unstage the whole rename", "Снимите переименование целиком")
                    .into(),
            );
            return;
        }
        let mut pick = StageSelection {
            path: path.to_owned(),
            ..Default::default()
        };
        let mut numbers = BTreeSet::new();
        for item in items {
            match item {
                DiffItem::HunkHeader { hunk_index } => pick.hunks.push(hunk_index + 1),
                DiffItem::RawLine {
                    hunk_index,
                    raw_line_index,
                } => {
                    let line = &hunks[hunk_index].lines[raw_line_index];
                    if let Some(n) = line.new_line.or(line.old_line) {
                        numbers.insert(n);
                    }
                }
            }
        }
        pick.lines = numbers
            .into_iter()
            .map(|n| LineRange { start: n, end: n })
            .collect();
        if pick.hunks.is_empty() && pick.lines.is_empty() {
            return;
        }
        let request = StageRequest {
            reverse: key.pair == DiffPair::HeadIndex,
            count: 1,
            selections: vec![pick],
            expected: Some(self.diff.as_ref().unwrap().bytes.clone()),
        };
        self.dispatch_index(Command::Stage(request), selector, l);
    }
}

pub(super) fn response(result: WtResult<Reply>) -> Result<Reply, String> {
    match result {
        Err(WtError::GitIndexLocked { path }) => Ok(Reply::Refusal(format!(
            "index.lock: {}",
            clean_text(&path.display().to_string())
        ))),
        Err(WtError::IndexMergeConflict { report }) => Ok(Reply::Refusal(
            report
                .conflicts
                .iter()
                .map(|c| {
                    let range = c
                        .range
                        .map(|(a, b)| format!(": {a}-{b}"))
                        .unwrap_or_default();
                    format!("{}{range}", clean_text(&c.path))
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )),
        other => other.map_err(|e| e.to_string()),
    }
}
