#![deny(unsafe_code)]
//! Cached shelf presentation and request-bound conflict/shelf interactions.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use conflict_resolver::{ConflictResolverModal, ResolverAction};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use vibe_wt::git_client::ConflictResolution;

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Target {
    Conflict(String),
    Shelf(String),
    Stash(usize),
}
pub(super) struct RequestedTarget {
    root: PathBuf,
    generation: u64,
    target: Target,
}
impl Command {
    pub(super) fn is_mutation(&self) -> bool {
        matches!(
            self,
            Self::ModeCounts
                | Self::Stage(..)
                | Self::SwitchMode(..)
                | Self::InspectPush
                | Self::RunPush(..)
                | Self::RunFetch(_)
                | Self::RunPull(..)
                | Self::RunCommitExt { .. }
                | Self::RunUndo { .. }
                | Self::Partial(..)
                | Self::RunRollback { .. }
                | Self::Mutate { .. }
                | Self::SaveConflict { .. }
                | Self::RunShelveSelected { .. }
                | Self::RunUnshelve { .. }
                | Self::RunRenameShelf { .. }
                | Self::RunDeleteShelf { .. }
                | Self::RunStashApply { .. }
                | Self::RunStashDrop { .. }
        )
    }
}
impl CommitScreenState {
    pub(crate) fn conflict_resolver_open(&self) -> bool {
        matches!(self.overlay, Some(Overlay::ConflictResolver(_)))
    }
    pub(crate) fn shelf_preview_open(&self) -> Option<&str> {
        self.preview.as_ref().map(|p| p.title.as_str())
    }
    fn row_target(&self) -> Option<Target> {
        let rows = self.rows();
        let row = rows.get(self.cursor)?;
        match row.category {
            8 => row.path.clone().map(Target::Conflict),
            6 => Some(Target::Shelf(row.key.clone())),
            10 => row.key.parse().ok().map(Target::Stash),
            _ => None,
        }
    }
    fn bind_target(&mut self, target: Target) {
        self.requested = self.root.clone().map(|root| RequestedTarget {
            root,
            generation: self.generation,
            target,
        });
    }
    fn target_matches(&self, target: &Target) -> bool {
        self.requested.as_ref().is_some_and(|r| {
            self.root.as_ref() == Some(&r.root)
                && r.generation == self.generation
                && &r.target == target
                && self.row_target().as_ref() == Some(target)
        })
    }
    pub(super) fn shelf_rows(&self, rows: &mut Vec<Row>) {
        let Some(s) = &self.snapshot else { return };
        let row = |key: String, label: String, depth, paths, category| Row {
            pair: DiffPair::HeadDisk,
            key,
            label,
            depth,
            paths,
            category,
            path: None,
            list: None,
        };
        rows.push(row("shelves".into(), String::new(), 0, vec![], 5));
        if !self.collapsed.contains("shelves") {
            for shelf in &s.shelves {
                let paths: BTreeSet<_> = shelf
                    .staged_entries
                    .iter()
                    .chain(&shelf.working_entries)
                    .chain(&shelf.untracked_entries)
                    .map(|e| e.path.clone())
                    .collect();
                rows.push(row(
                    shelf.shelf_id.clone(),
                    clean_text(shelf.title.as_deref().unwrap_or(&shelf.branch)),
                    1,
                    paths.into_iter().collect(),
                    6,
                ));
            }
        }
        if !s.stashes.is_empty() {
            rows.push(row(
                "git-stash".into(),
                format!("git stash ({})", s.stashes.len()),
                0,
                vec![],
                9,
            ));
            if self.collapsed.contains("git-stash") {
                return;
            }
            for stash in &s.stashes {
                rows.push(row(
                    stash.index.to_string(),
                    format!("{}: {}", stash.selector, clean_text(&stash.message)),
                    1,
                    vec![],
                    10,
                ));
            }
        }
    }
    pub(super) fn request_shelf_preview(&mut self) -> bool {
        let target = self.row_target();
        if let Some(target @ (Target::Shelf(_) | Target::Stash(_))) = target {
            if self.target_matches(&target) {
                return true;
            }
            self.preview = None;
            self.diff = None;
            self.diff_path = None;
            self.bind_target(target.clone());
            self.enqueue(match target {
                Target::Shelf(shelf_id) => Command::LoadShelfPreview { shelf_id },
                Target::Stash(index) => Command::LoadStashPreview { index },
                _ => unreachable!(),
            });
            return true;
        }
        self.preview = None;
        if self
            .requested
            .as_ref()
            .is_some_and(|r| Some(&r.target) != target.as_ref())
        {
            self.requested = None;
        }
        // Conflict inspection uses index stages, including special leaves, never a regular diff.
        if matches!(target, Some(Target::Conflict(_))) {
            self.diff = None;
            self.diff_path = None;
            return true;
        }
        false
    }
    pub(super) fn special_tree_key(&mut self, code: K, selector: bool, lang: UiLang) -> bool {
        if code == K::Enter {
            match self.row_target() {
                Some(target @ Target::Conflict(_)) if !self.busy => {
                    let Target::Conflict(rel_path) = target.clone() else {
                        unreachable!()
                    };
                    self.bind_target(target);
                    self.enqueue(Command::LoadThreeWay { rel_path });
                    return true;
                }
                Some(Target::Shelf(shelf_id)) => {
                    self.run_shelf_command(
                        Command::RunUnshelve {
                            shelf_id,
                            keep_shelf: false,
                        },
                        selector,
                        lang,
                    );
                    return true;
                }
                _ => {}
            }
        }
        if code == K::Char(' ') {
            if let Some(row) = self
                .rows()
                .get(self.cursor)
                .filter(|r| matches!(r.category, 5 | 9))
            {
                if !self.collapsed.remove(&row.key) {
                    self.collapsed.insert(row.key.clone());
                }
                return true;
            }
        }
        false
    }
    pub(super) fn run_shelf_command(&mut self, command: Command, selector: bool, lang: UiLang) {
        if self.staging() && !matches!(command, Command::SaveConflict { .. }) {
            return;
        }
        if !self.refuse_mutation(selector, lang) {
            self.busy = true;
            self.enqueue(command);
        }
    }
    pub(super) fn request_shelve(&mut self, selector: bool, lang: UiLang) {
        if self.staging() {
            return;
        }
        if !self.refuse_mutation(selector, lang) {
            self.overlay = Some(Overlay::ShelveTitle(String::new()));
        }
    }
    pub(super) fn shelve_title(&mut self, title: String, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        let known_paths = self.all_paths();
        let mut selection = self.selection.clone();
        if selection.resolve_selected_paths(&known_paths).is_empty() {
            if let Some(path) = self.current_path().filter(|p| known_paths.contains(p)) {
                selection.select_all(&[path]);
            }
        }
        if selection.resolve_selected_paths(&known_paths).is_empty() {
            self.notice = Some(
                lang.tr(
                    "Select changes or focus a file",
                    "Выберите изменения или файл",
                )
                .into(),
            );
            return;
        }
        let title = (!title.trim().is_empty()).then(|| title.trim().to_owned());
        self.run_shelf_command(
            Command::RunShelveSelected {
                selection,
                known_paths,
                title,
                keep_local: false,
            },
            selector,
            lang,
        );
    }
    pub(super) fn danger(&mut self, action: DangerAction, selector: bool, lang: UiLang) {
        if self.refuse_mutation(selector, lang) {
            return;
        }
        if let Some(root) = self.root.clone() {
            self.overlay = Some(Overlay::DangerConfirm(Confirmation {
                root,
                generation: self.generation,
                confirm_focused: false,
                action,
            }));
        }
    }
    pub(super) fn shelf_menu_indices(&self) -> Option<Vec<usize>> {
        match self.row_target() {
            Some(Target::Shelf(_)) => Some(vec![11, 12, 17, 13]),
            Some(Target::Stash(_)) => Some(vec![14, 15, 16]),
            _ => None,
        }
    }
    pub(super) fn shelf_menu(&mut self, index: usize, selector: bool, lang: UiLang) {
        match (index, self.row_target()) {
            (10, _) => self.request_shelve(selector, lang),
            (11 | 12, Some(Target::Shelf(shelf_id))) => self.run_shelf_command(
                Command::RunUnshelve {
                    shelf_id,
                    keep_shelf: index == 12,
                },
                selector,
                lang,
            ),
            (17, Some(Target::Shelf(shelf_id))) => {
                let input = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.shelves.iter().find(|m| m.shelf_id == shelf_id))
                    .and_then(|m| m.title.clone())
                    .unwrap_or_default();
                self.overlay = Some(Overlay::RenameShelf { shelf_id, input });
            }
            (13, Some(Target::Shelf(shelf_id))) => {
                self.danger(DangerAction::DeleteShelf { shelf_id }, selector, lang)
            }
            (14 | 15, Some(Target::Stash(stash))) => self.run_shelf_command(
                Command::RunStashApply {
                    index: stash,
                    pop: index == 15,
                },
                selector,
                lang,
            ),
            (16, Some(Target::Stash(index))) => {
                self.danger(DangerAction::DropStash { index }, selector, lang)
            }
            _ => {}
        }
    }
    pub(super) fn resolver_key(&mut self, key: KeyEvent, selector: bool, lang: UiLang) {
        let Some(Overlay::ConflictResolver(mut modal)) = self.overlay.take() else {
            return;
        };
        let resolution = match modal.handle_key(key, lang) {
            ResolverAction::Handled => {
                self.overlay = Some(Overlay::ConflictResolver(modal));
                return;
            }
            ResolverAction::Close => {
                self.requested = None;
                return;
            }
            ResolverAction::SaveResolved(lines) => {
                ConflictResolution::ResolvedBytes(modal.resolved_bytes(&lines))
            }
            ResolverAction::ChooseWhole(resolution) => resolution,
        };
        let rel_path = modal.rel_path.clone();
        if !self.target_matches(&Target::Conflict(rel_path.clone())) {
            return;
        }
        if self.refuse_mutation(selector, lang) {
            self.overlay = Some(Overlay::ConflictResolver(modal));
            return;
        }
        self.run_shelf_command(
            Command::SaveConflict {
                rel_path,
                resolution,
            },
            selector,
            lang,
        );
    }
    pub(super) fn accept_shelf_reply(&mut self, reply: Reply) -> Option<Reply> {
        match reply {
            Reply::ThreeWay(file) => {
                if self.target_matches(&Target::Conflict(file.rel_path.clone())) {
                    self.overlay = Some(Overlay::ConflictResolver(
                        ConflictResolverModal::from_three_way(
                            &file,
                            self.snapshot
                                .as_ref()
                                .and_then(|s| {
                                    s.repo
                                        .conflicts
                                        .current_branch
                                        .clone()
                                        .or_else(|| s.repo.branch.clone())
                                })
                                .unwrap_or_else(|| "HEAD".into()),
                            self.snapshot
                                .as_ref()
                                .and_then(|s| s.repo.conflicts.incoming_label.clone())
                                .unwrap_or_else(|| "incoming".into()),
                        ),
                    ));
                }
            }
            Reply::ShelfPreview { shelf_id, files } => {
                if self.target_matches(&Target::Shelf(shelf_id)) {
                    self.preview = Some(Preview::new(
                        self.rows()[self.cursor].label.clone(),
                        files,
                        false,
                        self.diff_prefs,
                    ));
                }
            }
            Reply::StashPreview { index, diff } => {
                if self.target_matches(&Target::Stash(index)) {
                    self.preview = Some(Preview::new(
                        format!("stash@{{{index}}}"),
                        stash_files(&diff),
                        true,
                        self.diff_prefs,
                    ));
                }
            }
            Reply::ConflictSaved(path) => {
                self.notice = Some(format!("Resolved / Разрешено: {}", clean_text(&path)));
                self.reload_shelf();
            }
            Reply::Shelved(report) => {
                self.selection.clear_all();
                self.collapsed.remove("shelves");
                self.notice = Some(format!(
                    "Shelved / Отложено: {}",
                    report.shelved_paths.len()
                ));
                self.reload_shelf();
            }
            Reply::Unshelved(outcome) => {
                self.notice = Some(match outcome {
                    vibe_wt::shelf::ShelfRestoreOutcome::Applied { restored_paths } => {
                        format!("Restored / Восстановлено: {restored_paths}")
                    }
                    vibe_wt::shelf::ShelfRestoreOutcome::Conflicted { conflicts } => format!(
                        "Shelf kept; conflicts / Полка сохранена; конфликты: {}",
                        conflicts
                            .iter()
                            .map(|c| clean_text(&c.path))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                });
                self.reload_shelf();
            }
            Reply::StashResult(msg) => {
                self.notice = Some(format!("git stash: {}", clean_text(&msg)));
                self.reload_shelf();
            }
            other => return Some(other),
        }
        None
    }
    fn reload_shelf(&mut self) {
        if let Some(root) = self.root.clone() {
            self.activate(root);
        }
    }
}

fn stash_files(diff: &str) -> Vec<vibe_wt::shelf::ShelfPreviewFile> {
    let mut files: Vec<vibe_wt::shelf::ShelfPreviewFile> = Vec::new();
    // Read only command records with the installed diff grammar. Never build a
    // syntax tree of the patch body before the shared size gate runs.
    let mut parser = tree_sitter::Parser::new();
    let grammar = parser
        .set_language(&tree_sitter_diff::LANGUAGE.into())
        .is_ok();
    for line in diff.split_inclusive('\n') {
        let command = grammar
            && line.starts_with("diff ")
            && parser.parse(line, None).is_some_and(|tree| {
                tree.root_node()
                    .named_child(0)
                    .is_some_and(|block| block.kind() == "block")
            });
        if command || files.is_empty() {
            let path = if command {
                line.trim_end().rsplit_once(" b/").map(|(_, p)| p)
            } else {
                None
            };
            files.push(vibe_wt::shelf::ShelfPreviewFile {
                rel_path: path.unwrap_or("stash").into(),
                layer: "stash".into(),
                diff_text: String::new(),
                hunk_summary: None,
            });
        }
        if let Some(file) = files.last_mut() {
            file.diff_text.push_str(line);
        }
    }
    files
}

#[test]
fn stash_file_boundaries_keep_paths_and_binary_metadata() {
    let files = stash_files(
        "diff --git a/a file.rs b/a file.rs\n@@ -1 +1 @@\n-old\n+new\ndiff --git a/b b/b\nBinary files a/b and b/b differ\n",
    );
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].rel_path, "a file.rs");
    assert_eq!(files[1].rel_path, "b");
    assert!(matches!(
        dv::DiffDocument::from_patch(&files[1].diff_text, false),
        dv::DiffLimitState::Binary
    ));
}
