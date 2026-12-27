#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::settings::ui_prefs::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
impl CommitScreenState {
    #[cfg(test)]
    pub(crate) fn diff_mode(&self) -> DiffViewMode {
        self.diff_prefs.view_mode
    }
    fn persist(&mut self, selector: bool, key: &str, value: toml::Value) {
        if selector || cfg!(test) {
            return;
        }
        if let Some(root) = &self.root
            && let Err(e) = crate::commands::prefs::load(root)
                .and_then(|loaded| set_diff_pref_key(&loaded.paths, key, value))
        {
            self.notice = Some(e.to_string());
        }
    }
    pub(super) fn diff_key(
        &mut self,
        key: KeyEvent,
        selector: bool,
        lang: UiLang,
    ) -> Option<CommitAction> {
        let done = Some(CommitAction::Handled);
        if key.code == K::F(6) && key.modifiers == M::NONE {
            if self.preview.is_none() && !self.staging() && !self.refuse_mutation(selector, lang) {
                self.open_move();
            }
            return done;
        }
        match (key.code, key.modifiers) {
            (K::Char('f'), M::NONE) => {
                self.zoom = !self.zoom;
                self.notice = None;
                return done;
            }
            (K::Esc, M::NONE) if self.zoom => {
                self.zoom = false;
                return done;
            }
            (K::Down, M::ALT) | (K::Char('J'), M::SHIFT | M::NONE) if self.preview.is_some() => {
                self.preview.as_mut()?.step(true);
                return done;
            }
            (K::Up, M::ALT) | (K::Char('K'), M::SHIFT | M::NONE) if self.preview.is_some() => {
                self.preview.as_mut()?.step(false);
                return done;
            }
            (K::Char('u' | 'U') | K::F(8), _) | (K::Char('z'), M::CONTROL)
                if self.preview.is_some() =>
            {
                return done;
            }
            (K::Char('z'), M::CONTROL) if self.last_revert_receipt.is_some() => {
                if !self.refuse_mutation(selector, lang) {
                    self.partial(
                        Partial::Undo(self.last_revert_receipt.clone().unwrap()),
                        lang,
                    );
                }
                return done;
            }
            (K::Char('v'), M::NONE)
                if self.preview.is_none() && self.diff.is_none() && self.diff_width.get() == 0 =>
            {
                self.diff_prefs.view_mode = DiffViewMode::SideBySide;
                return done;
            }
            _ => {}
        }
        if self
            .diff_key
            .as_ref()
            .is_some_and(|k| k.pair == DiffPair::HeadIndex)
            && matches!(key.code, K::Char('e' | 'u' | 'U') | K::F(8))
        {
            return done;
        }
        let readonly = self.preview.is_some();
        let v = if let Some(p) = &mut self.preview {
            p.view_mut()?
        } else {
            self.diff.as_mut()?.view.get_mut()
        };
        let mut pref = None;
        let mut reload = false;
        match (key.code, key.modifiers) {
            (K::Char('v'), M::NONE) => {
                self.narrow_notice = v.toggle_mode(self.diff_width.get(), true, lang);
                if self.narrow_notice.is_none() {
                    pref = Some((
                        DIFF_VIEW_MODE,
                        if v.prefs.view_mode == DiffViewMode::Unified {
                            "inline"
                        } else {
                            "side-by-side"
                        }
                        .into(),
                    ));
                }
            }
            (K::Char('w'), M::NONE) => {
                v.toggle_word_diff();
                pref = Some((DIFF_WORD_DIFF, v.prefs.word_diff.into()));
            }
            (K::Char('W'), M::SHIFT | M::NONE) if !readonly => {
                let show = v.prefs.whitespace != WhitespaceMode::None;
                v.prefs.whitespace = if show {
                    WhitespaceMode::None
                } else {
                    WhitespaceMode::All
                };
                pref = Some((DIFF_WHITESPACE, show.into()));
                reload = true;
            }
            (K::Char('+' | '-'), M::NONE | M::SHIFT) => {
                v.adjust_context(if key.code == K::Char('+') { 1 } else { -1 });
                pref = Some((DIFF_CONTEXT_LINES, (v.prefs.context_lines as i64).into()));
            }
            (K::Enter, M::NONE)
                if matches!(
                    v.source(),
                    dv::DiffLimitState::TooLarge {
                        hard_capped: false,
                        ..
                    }
                ) =>
            {
                if readonly {
                    self.preview.as_mut()?.show_anyway();
                    return done;
                }
                self.show_anyway = true;
                reload = true;
            }
            (K::Char('z') | K::Enter, M::NONE) => {
                v.toggle_fold();
            }
            (K::Char('Z'), M::SHIFT | M::NONE) => v.toggle_all_folds(),
            (K::Char('h') | K::Left, M::NONE) => v.pan_left(),
            (K::Char('l') | K::Right, M::NONE) => v.pan_right(),
            (K::Char('k') | K::Up, M::NONE) => v.up(),
            (K::Char('j') | K::Down, M::NONE) => v.down(),
            (K::PageDown, M::NONE) => v.page_down(),
            (K::PageUp, M::NONE) => v.page_up(),
            (K::Home, M::NONE) => v.home(),
            (K::End, M::NONE) => v.end(),
            (K::Char(']') | K::F(7), M::NONE) | (K::Char('['), M::NONE) | (K::F(7), M::SHIFT) => {
                let next = key.code != K::Char('[') && key.modifiers == M::NONE;
                let result = if next { v.next_hunk() } else { v.prev_hunk() };
                if result != dv::HunkNavOutcome::Moved {
                    if let Some(p) = &mut self.preview {
                        p.step(next);
                    } else {
                        self.jump_file(next);
                    }
                    return done;
                }
            }
            _ if readonly => return None,
            (K::Char('e'), M::NONE) => {
                let line = v.current_right_line();
                let d = self.diff.as_ref()?;
                if d.is_secret_masked {
                    return None;
                }
                return Some(CommitAction::Edit(
                    self.root.as_ref()?.join(&d.rel_path),
                    line,
                ));
            }
            (K::Char('V'), M::SHIFT | M::NONE) => {
                self.range_anchor = if self.range_anchor.is_some() {
                    None
                } else {
                    Some(v.cursor)
                };
            }
            (K::Up | K::Down, M::SHIFT) => {
                let from = *self.range_anchor.get_or_insert(v.cursor);
                if key.code == K::Up {
                    v.up();
                } else {
                    v.down();
                }
                let to = v.cursor;
                if !self.staging() {
                    self.select_rows(from, to);
                }
                return done;
            }
            (K::Char('s' | ' ' | 'u'), M::NONE) | (K::Char('U'), M::NONE | M::SHIFT) => {
                self.change_at(key.code, selector, lang);
                return done;
            }
            _ => return None,
        }
        if readonly {
            return done;
        }
        self.diff_prefs = v.prefs;
        if let Some((key, value)) = pref {
            self.persist(selector, key, value);
        }
        if reload && let Some(path) = self.diff_path.clone() {
            self.diff = None;
            self.range_anchor = None;
            self.load_diff(path);
        }
        done
    }
    pub(super) fn items(&self, row: usize, lines: bool) -> Vec<DiffItem> {
        let Some((_, hunks)) = self.selectable_hunks() else {
            return vec![];
        };
        let v = self.diff.as_ref().unwrap().view.borrow();
        let doc = v.document().unwrap();
        let Some(overlay) = v.selection_overlay() else {
            return vec![];
        };
        let (block, coord) = match v.projection.rows.get(row) {
            Some(dv::DiffRow::HunkHeader(i)) => (*i, None),
            Some(&dv::DiffRow::CodePair {
                row_id,
                old_idx,
                new_idx,
                kind,
            }) if kind != dv::DiffKind::Context => (
                doc.changes.partition_point(|c| c.pairs.end <= row_id),
                Some(doc.coordinates(dv::Pair {
                    old_idx,
                    new_idx,
                    kind,
                })),
            ),
            _ => return vec![],
        };
        let Some(h) = overlay.hunks.get(&block) else {
            return vec![];
        };
        let mut result = vec![];
        for &hunk_index in &h.hunk_indices {
            if !self.owned(&self.diff.as_ref().unwrap().rel_path, hunk_index) {
                continue;
            }
            if let Some((a, b)) = coord
                && (h.expanded || lines)
            {
                for (i, l) in hunks[hunk_index].lines.iter().enumerate() {
                    if a.is_some() && l.old_line == a || b.is_some() && l.new_line == b {
                        result.push(DiffItem::RawLine {
                            hunk_index,
                            raw_line_index: i,
                        });
                    }
                }
            } else if !lines {
                result.push(DiffItem::HunkHeader { hunk_index });
            }
        }
        result
    }
    fn select_rows(&mut self, a: usize, b: usize) {
        for row in a.min(b)..=a.max(b) {
            for item in self.items(row, true) {
                if let DiffItem::RawLine {
                    hunk_index,
                    raw_line_index,
                } = item
                {
                    let path = self.diff_path.clone().unwrap();
                    self.expanded_hunks.insert((path.clone(), hunk_index));
                    if !self.line_selected(&path, hunk_index, raw_line_index) {
                        self.toggle_diff_item(item);
                    }
                }
            }
        }
        self.refresh_overlay();
    }
    fn change_at(&mut self, key: K, selector: bool, lang: UiLang) {
        // A delayed diff must not turn a mark into an index edit (or vice versa).
        if key == K::Char(' ')
            && self
                .diff_key
                .as_ref()
                .is_some_and(|k| (k.pair == DiffPair::HeadDisk) == self.staging())
        {
            return;
        }
        let row = self.diff.as_ref().unwrap().view.borrow().cursor;
        let items = self.items(row, false);
        let Some(&first) = items.first() else {
            self.notice = Some(lang.tr("Focus a change first", "Выберите изменение").into());
            return;
        };
        let path = self.diff_path.clone().unwrap();
        let index = match first {
            DiffItem::HunkHeader { hunk_index } | DiffItem::RawLine { hunk_index, .. } => {
                hunk_index
            }
        };
        match key {
            K::Char(' ') if self.staging() => {
                self.stage_items(items, selector, lang);
                return;
            }
            K::Char(' ') => {
                for item in items {
                    self.toggle_diff_item(item);
                }
            }
            K::Char('s') => {
                let k = (path, index);
                if !self.expanded_hunks.remove(&k) {
                    self.expanded_hunks.insert(k);
                }
            }
            _ => {
                if self.refuse_mutation(selector, lang) {
                    return;
                }
                let hunks = &self.raw_hunks[&path];
                let lines = if key == K::Char('U') {
                    let selected: Vec<_> = (0..hunks[index].lines.len())
                        .filter(|&i| self.line_selected(&path, index, i))
                        .map(|i| LineRange { start: i, end: i })
                        .collect();
                    if selected.is_empty() {
                        self.notice = Some(
                            lang.tr("Select lines first", "Сначала выберите строки")
                                .into(),
                        );
                        return;
                    }
                    Some(selected)
                } else {
                    None
                };
                self.partial(
                    Partial::Revert {
                        path,
                        bytes: self.diff.as_ref().unwrap().bytes.clone(),
                        hunks: hunks.clone(),
                        selection: HunkSelection {
                            hunk_index: index,
                            lines,
                        },
                    },
                    lang,
                );
                return;
            }
        }
        self.refresh_overlay();
    }
}
