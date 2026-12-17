specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::diff_render::{number, pair, style};
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use vibe_wt::git_client::{DiffLine, DiffLineKind};
#[derive(Default)]
pub(super) struct CommitRenderCache {
    tree: Option<(u64, Arc<Vec<Row>>)>,
    diff: Option<(u64, Arc<BaseDiff>)>,
    #[cfg(test)]
    hits: usize,
}
#[derive(Default)]
struct BaseDiff {
    rows: Vec<Line<'static>>,
    jumps: Vec<u16>,
    mapping: Vec<Vec<DiffItem>>,
    items: Vec<DiffItem>,
}
impl CommitScreenState {
    fn tree_key_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        let Some(s) = &self.snapshot else {
            return h.finish();
        };
        (
            &self.filter,
            self.grouping as u8,
            &self.collapsed,
            self.amend,
            self.amend_preview.as_ref().map(|p| &p.changed_paths),
        )
            .hash(&mut h);
        let changes = &s.repo.changes;
        changes.entries.len().hash(&mut h);
        for e in &changes.entries {
            (
                &e.rel_path,
                &e.old_path,
                std::mem::discriminant(&e.kind),
                e.is_dir,
                e.staged_outside_vwt,
                e.staged,
                e.unstaged,
            )
                .hash(&mut h);
        }
        let conflicts = &s.repo.conflicts;
        (conflicts.in_progress.is_some(), conflicts.entries.len()).hash(&mut h);
        for e in &conflicts.entries {
            e.rel_path.hash(&mut h);
        }
        (&s.lists.active_id, s.lists.lists.len()).hash(&mut h);
        for l in &s.lists.lists {
            (&l.id, &l.name, &l.paths).hash(&mut h);
        }
        s.shelves.len().hash(&mut h);
        for shelf in &s.shelves {
            (&shelf.shelf_id, &shelf.title, &shelf.branch).hash(&mut h);
            for entries in [
                &shelf.staged_entries,
                &shelf.working_entries,
                &shelf.untracked_entries,
            ] {
                entries.len().hash(&mut h);
                for e in entries {
                    e.path.hash(&mut h);
                }
            }
        }
        s.stashes.len().hash(&mut h);
        for stash in &s.stashes {
            (stash.index, &stash.selector, &stash.message).hash(&mut h);
        }
        h.finish()
    }
    pub(super) fn rows(&self) -> Arc<Vec<Row>> {
        let key = self.tree_key_hash();
        {
            let cache = &mut *self.render_cache.borrow_mut();
            if let Some((old, rows)) = &cache.tree
                && *old == key
            {
                #[cfg(test)]
                {
                    cache.hits += 1;
                }
                return rows.clone();
            }
        }
        let rows = Arc::new(self.build_rows());
        self.render_cache.borrow_mut().tree = Some((key, rows.clone()));
        rows
    }
    fn diff_hash(&self, width: u16, theme: &Theme, lang: UiLang) -> u64 {
        let mut h = DefaultHasher::new();
        let (path, hunks) = self.selectable_hunks().unwrap();
        let diff = self.diff.as_ref().unwrap();
        (
            path,
            &diff.rel_path,
            diff.truncated,
            diff.is_secret_masked,
            self.reveal_secrets,
            self.diff_mode as u8,
            width,
            &self.expanded_hunks,
            lang as u8,
            theme.palette_name(),
            theme.tier() as u8,
        )
            .hash(&mut h);
        self.selection.is_selected(path).hash(&mut h);
        if let Some(ss) = self.selection.hunk_selections().get(path) {
            ss.len().hash(&mut h);
            for s in ss {
                (s.hunk_index, s.lines.as_ref().map(Vec::len)).hash(&mut h);
                for range in s.lines.iter().flatten() {
                    (range.start, range.end).hash(&mut h);
                }
            }
        }
        for raw in hunks {
            (
                raw.hunk_index,
                raw.old_start,
                raw.old_count,
                raw.new_start,
                raw.new_count,
                raw.lines.len(),
            )
                .hash(&mut h);
            for l in &raw.lines {
                (
                    std::mem::discriminant(&l.kind),
                    l.old_line,
                    l.new_line,
                    &l.raw_bytes,
                )
                    .hash(&mut h);
            }
        }
        h.finish()
    }
    pub(super) fn raw_rows(
        &self,
        width: u16,
        theme: &Theme,
        lang: UiLang,
    ) -> (Vec<Line<'static>>, Vec<u16>) {
        let key = self.diff_hash(width, theme, lang);
        let cached = self
            .render_cache
            .borrow()
            .diff
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, base)| base.clone());
        let base = if let Some(base) = cached {
            #[cfg(test)]
            {
                self.render_cache.borrow_mut().hits += 1;
            }
            base
        } else {
            let base = Arc::new(self.build_raw_rows(width, theme, lang));
            self.render_cache.borrow_mut().diff = Some((key, base.clone()));
            base
        };
        let mut rows = base.rows.clone();
        if self.focus == CommitFocus::Diff
            && let Some(item) = base.items.get(self.diff_cursor)
            && let Some(i) = base.mapping.iter().position(|row| row.contains(item))
        {
            rows[i + 1].style = theme.row_selection();
        }
        (rows, base.jumps.clone())
    }
    fn build_raw_rows(&self, width: u16, theme: &Theme, lang: UiLang) -> BaseDiff {
        let Some((path, hunks)) = self.selectable_hunks() else {
            return BaseDiff::default();
        };
        let mut rows = vec![Line::styled(
            lang.tr("HEAD → working files", "HEAD → рабочие файлы"),
            theme.dim(),
        )];
        let mut jumps = vec![];
        let mut mapping = Vec::new();
        for row in self.raw_projection(width) {
            let line = match row[0] {
                DiffItem::HunkHeader { hunk_index } => {
                    let Some(h) = hunks.iter().find(|h| h.hunk_index == hunk_index) else {
                        continue;
                    };
                    jumps.push(rows.len() as u16);
                    let selected = h
                        .lines
                        .iter()
                        .enumerate()
                        .filter(|(i, l)| {
                            l.kind != RawLineKind::Context
                                && self.line_selected(path, hunk_index, *i)
                        })
                        .count();
                    let total = h
                        .lines
                        .iter()
                        .filter(|l| l.kind != RawLineKind::Context)
                        .count();
                    let check = if selected == 0 {
                        "[ ]"
                    } else if selected == total {
                        "[x]"
                    } else {
                        "[-]"
                    };
                    let expanded = self.expanded_hunks.contains(&(path.into(), hunk_index));
                    let glyph = match (theme.tier() == Tier::T0, expanded) {
                        (true, true) => "v",
                        (true, false) => ">",
                        (false, true) => "▾",
                        _ => "▸",
                    };
                    Line::styled(
                        format!(
                            "{check} {glyph} @@ -{},{} +{},{} @@",
                            h.old_start, h.old_count, h.new_start, h.new_count
                        ),
                        theme.dim(),
                    )
                }
                DiffItem::RawLine { .. } => {
                    let lines: Vec<_> = row
                        .iter()
                        .filter_map(|item| {
                            let DiffItem::RawLine {
                                hunk_index,
                                raw_line_index,
                            } = *item
                            else {
                                return None;
                            };
                            let raw = hunks
                                .iter()
                                .find(|h| h.hunk_index == hunk_index)?
                                .lines
                                .get(raw_line_index)?;
                            let added = raw.kind == RawLineKind::Added;
                            let check = if !self.expanded_hunks.contains(&(path.into(), hunk_index))
                            {
                                ""
                            } else if self.line_selected(path, hunk_index, raw_line_index) {
                                "[x] "
                            } else {
                                "[ ] "
                            };
                            Some(DiffLine {
                                eol: vibe_wt::git_client::DiffEol::None,
                                kind: if added {
                                    DiffLineKind::Added
                                } else {
                                    DiffLineKind::Removed
                                },
                                old_line: raw.old_line,
                                new_line: raw.new_line,
                                text: format!(
                                    "{check}{}{}",
                                    if added { "+" } else { "-" },
                                    clean_text(&String::from_utf8_lossy(&raw.raw_bytes))
                                ),
                            })
                        })
                        .collect();
                    if self.diff_mode == CommitDiffMode::SideBySide && width >= 72 {
                        pair(
                            lines.iter().find(|l| l.kind == DiffLineKind::Removed),
                            lines.iter().find(|l| l.kind == DiffLineKind::Added),
                            width,
                            theme,
                        )
                    } else {
                        let Some(l) = lines.first() else {
                            continue;
                        };
                        Line::styled(
                            format!(
                                "{:>4} {:>4} {}",
                                number(l.old_line),
                                number(l.new_line),
                                l.text
                            ),
                            style(l.kind, theme),
                        )
                    }
                }
            };
            mapping.push(row);
            rows.push(line);
        }
        if self.diff.as_ref().is_some_and(|d| d.truncated) {
            rows.push(Line::styled(
                lang.tr("Diff truncated", "Различия сокращены"),
                theme.dim(),
            ));
        }
        BaseDiff {
            rows,
            jumps,
            mapping,
            items: self.diff_items(),
        }
    }
    #[cfg(test)]
    pub(crate) fn cache_hits_for_test(&self) -> usize {
        self.render_cache.borrow().hits
    }
    #[cfg(test)]
    pub(crate) fn seed_for_cache_test(&mut self) {
        let repo = tests::fixture();
        let root = repo.path();
        let mut selection = SelectionSet::default();
        let known_paths = vec!["src/auth.rs".to_owned()];
        selection.select_all(&known_paths);
        execute(
            root,
            Command::RunShelveSelected {
                selection,
                known_paths,
                title: Some("saved".into()),
                keep_local: true,
            },
        )
        .unwrap();
        self.load_sync_for_test(root);
        assert!(!self.snapshot.as_ref().unwrap().shelves.is_empty());
        self.collapsed.clear();
        let path = "a.txt".to_owned();
        let Reply::DiffAndHunks {
            diff, raw_hunks, ..
        } = execute(
            root,
            Command::LoadDiffAndHunks {
                rel_path: path.clone(),
                old_path: None,
                reveal_secrets: false,
            },
        )
        .unwrap()
        else {
            panic!()
        };
        self.diff = Some(diff);
        self.diff_path = Some(path.clone());
        self.raw_hunks.insert(path, raw_hunks);
        assert!(self.selectable_hunks().is_some());
    }
}

#[test]
fn rows_hit_and_same_length_shelf_rename_misses() {
    let mut s = CommitScreenState::default();
    s.seed_for_cache_test();
    let rows = s.rows();
    let before = s.cache_hits_for_test();
    assert!(Arc::ptr_eq(&rows, &s.rows()));
    assert_eq!(s.cache_hits_for_test(), before + 1);
    s.snapshot.as_mut().unwrap().shelves[0].title = Some("other".into());
    assert!(s.rows().iter().any(|r| r.label == "other"));
    assert_eq!(s.cache_hits_for_test(), before + 1);
}
#[test]
fn diff_hit_highlight_selection_and_palette() {
    use crate::commands::tree::tui::theme::PaletteName;
    let mut s = CommitScreenState::default();
    s.seed_for_cache_test();
    let theme = Theme::default();
    let h = s.raw_hunks["a.txt"][0].hunk_index;
    s.expanded_hunks.insert(("a.txt".into(), h));
    let draw = |s: &CommitScreenState| s.diff_rows(100, &theme, UiLang::En).0;
    let plain = draw(&s);
    let before = s.cache_hits_for_test();
    s.focus = CommitFocus::Diff;
    let focused = draw(&s);
    assert_eq!(s.cache_hits_for_test(), before + 1);
    assert_ne!(focused, plain);
    s.diff_cursor = 1;
    assert_ne!(draw(&s), focused);
    s.focus = CommitFocus::Tree;
    assert_eq!(draw(&s), plain);
    s.selection.select_all(&["a.txt".into()]);
    let selected = draw(&s);
    assert_ne!(selected, plain);
    let alt = Theme::new(PaletteName::RosePine, Tier::T0);
    assert_ne!(s.diff_rows(100, &alt, UiLang::En).0, selected);
    let raw = &mut s.raw_hunks.get_mut("a.txt").unwrap()[0].lines;
    raw.iter_mut()
        .find(|l| l.kind != RawLineKind::Context)
        .unwrap()
        .raw_bytes[0] = b'Z';
    assert_ne!(draw(&s), selected);
}
#[test]
fn fallback_diff_does_not_reuse_same_size_content() {
    let mut s = CommitScreenState::default();
    s.seed_for_cache_test();
    s.raw_hunks.clear();
    let draw = |s: &CommitScreenState| s.diff_rows(100, &Theme::default(), UiLang::En).0;
    let before = draw(&s);
    let line = s
        .diff
        .as_mut()
        .unwrap()
        .hunks
        .iter_mut()
        .flat_map(|h| &mut h.lines)
        .find(|l| l.kind == DiffLineKind::Added)
        .unwrap();
    line.text = "Z".repeat(line.text.len());
    assert_ne!(before, draw(&s));
}
