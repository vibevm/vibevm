#![deny(unsafe_code)]
//! Cached shelf presentation and request-bound conflict/shelf interactions.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::system::{
    panel::Panel,
    wrap::{display, truncate_tail},
};
use conflict_resolver::{ConflictResolverModal, ResolverAction};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
use ratatui_widgets::paragraph::Paragraph;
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
pub(super) struct Preview {
    title: String,
    files: Vec<vibe_wt::shelf::ShelfPreviewFile>,
}
impl Command {
    pub(super) fn is_mutation(&self) -> bool {
        matches!(
            self,
            Self::InspectPush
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
            self.diff_scroll = 0;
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
        if !self.refuse_mutation(selector, lang) {
            self.busy = true;
            self.enqueue(command);
        }
    }
    pub(super) fn request_shelve(&mut self, selector: bool, lang: UiLang) {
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
                    self.preview = Some(Preview {
                        title: self.rows()[self.cursor].label.clone(),
                        files,
                    });
                }
            }
            Reply::StashPreview { index, diff } => {
                if self.target_matches(&Target::Stash(index)) {
                    self.preview = Some(Preview {
                        title: format!("stash@{{{index}}}"),
                        files: stash_files(&diff),
                    });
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
    pub(super) fn draw_preview_or_diff(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        narrow: bool,
    ) {
        let Some(preview) = &self.preview else {
            self.draw_diff(area, buf, theme, lang, narrow);
            return;
        };
        let inner = Panel::paint(
            area,
            &format!(
                "{} · {}",
                lang.tr("Diff", "Различия"),
                clean_text(&preview.title)
            ),
            self.focus == CommitFocus::Diff && self.overlay.is_none(),
            theme,
            buf,
        );
        if preview.files.is_empty() {
            crate::commands::tree::tui::ui::system::empty::EmptyState::paint(
                inner,
                lang.tr("Empty shelf", "Полка пуста"),
                None,
                theme,
                buf,
            );
            return;
        }
        let mut lines = Vec::new();
        for file in &preview.files {
            let header = format_shelf_file_header(
                &file.rel_path,
                &file.layer,
                file.hunk_summary.as_deref(),
                lang,
            );
            lines.push(Line::styled(
                truncate_tail(
                    &display(&header, theme.tier()),
                    inner.width as usize,
                    theme.tier(),
                ),
                theme.text(),
            ));
            preview_lines(&mut lines, &file.diff_text, theme, lang);
        }
        Paragraph::new(lines)
            .scroll((self.diff_scroll, 0))
            .render(inner, buf);
    }
}

fn format_shelf_file_header(
    path: &str,
    layer: &str,
    hunk_summary: Option<&str>,
    lang: UiLang,
) -> String {
    let label = if layer == "stash" {
        "git stash"
    } else {
        lang.tr("shelved", "отложено")
    };
    let mut header = format!("{} · {label}", clean_text(path));
    if let Some(summary) = hunk_summary {
        header.push(' ');
        header.push_str(&clean_text(summary));
    }
    header
}
fn stash_files(diff: &str) -> Vec<vibe_wt::shelf::ShelfPreviewFile> {
    let mut files: Vec<vibe_wt::shelf::ShelfPreviewFile> = Vec::new();
    for line in diff.lines() {
        let header = line.strip_prefix("diff --git ");
        if header.is_some() || files.is_empty() {
            let path = header
                .and_then(|s| s.rsplit_once(" b/"))
                .map_or("stash", |(_, p)| p);
            files.push(vibe_wt::shelf::ShelfPreviewFile {
                rel_path: path.into(),
                layer: "stash".into(),
                diff_text: String::new(),
                hunk_summary: None,
            });
        }
        if header.is_none() {
            if let Some(file) = files.last_mut() {
                file.diff_text.push_str(line);
                file.diff_text.push('\n');
            }
        }
    }
    files
}
// Legacy shelf previews are full replacements without @@ ranges.
pub(super) fn preview_lines(out: &mut Vec<Line<'static>>, diff: &str, t: &Theme, l: UiLang) {
    let (mut old, mut new) = (1usize, 1usize);
    let mut started = false;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ -") {
            let start = |s: &str| s.split(',').next()?.parse::<usize>().ok();
            let mut fields = header.split_whitespace();
            if let (Some(a), Some(b)) = (
                fields.next().and_then(start),
                fields.next().and_then(|s| start(s.strip_prefix('+')?)),
            ) {
                old = a;
                new = b;
            }
            started = true;
            out.push(Line::styled(clean_text(line), t.dim()));
            continue;
        }
        if !started {
            if line.starts_with("--- ")
                || line.starts_with("index ")
                || line.starts_with("diff --git ")
            {
                continue;
            }
            if line.starts_with("+++ ") {
                started = true;
                continue;
            }
        }
        let (prefix, style) = match line {
            "[protected]" => {
                out.push(Line::styled(
                    l.tr("Secret masked", "Секрет скрыт"),
                    t.warning(),
                ));
                continue;
            }
            "[binary]" => {
                out.push(Line::styled(l.tr("Binary file", "Двоичный файл"), t.dim()));
                continue;
            }
            _ if line.starts_with("Binary files ") => {
                out.push(Line::styled(l.tr("Binary file", "Двоичный файл"), t.dim()));
                continue;
            }
            _ if line.starts_with('-') => (format!("{old:>4}     "), t.danger()),
            _ if line.starts_with('+') => (format!("     {new:>4}"), t.success()),
            _ if line.starts_with(' ') => (format!("{old:>4} {new:>4}"), t.text()),
            _ => {
                out.push(Line::styled(clean_text(line), t.dim()));
                continue;
            }
        };
        started = true;
        if !line.starts_with('+') {
            old = old.saturating_add(1);
        }
        if !line.starts_with('-') {
            new = new.saturating_add(1);
        }
        out.push(Line::styled(
            format!("{prefix} {}", clean_text(line)),
            style,
        ));
    }
}
