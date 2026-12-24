#![deny(unsafe_code)]
use super::*;
impl SourceEditor {
    pub(in super::super) fn refresh_matches(&mut self, preview: bool) {
        let Some(SourceOverlay::Find {
            query,
            origin_pos,
            origin_char,
            match_index,
            match_total,
            ..
        }) = &mut self.overlay
        else {
            return;
        };
        let rope = self.widget.document().rope();
        let opts = SearchOptions::default();
        if preview {
            self.last_match = None;
        }
        if query.is_empty() {
            *match_total = 0;
            *match_index = None;
            self.last_match = None;
            let pos = *origin_pos;
            if preview {
                self.restore_position(pos);
            }
            self.clear_search_markers();
            return;
        }
        if self.plain_only {
            let hit = search::find_next(rope, query, 0, opts).ok().flatten();
            *match_total = usize::from(hit.is_some());
            *match_index = self.last_match.filter(|_| hit.is_some()).map(|_| 1);
            return;
        }
        if preview {
            self.last_match = search::find_next(rope, query, *origin_char, opts)
                .ok()
                .flatten()
                .map(|hit| hit.start);
        }
        let hits = search::find_all(rope, query, opts).unwrap_or_default();
        self.search_ranges = Arc::new(hits.iter().map(|hit| hit.start..hit.end).collect());
        self.active_search_range = self
            .search_ranges
            .iter()
            .find(|r| Some(r.start) == self.last_match)
            .cloned();
        self.search_hit_lines.clear();
        self.search_hit_lines
            .extend(hits.iter().map(|hit| rope.char_to_line(hit.start)));
        self.search_hit_lines.dedup();
        self.active_search_line = self.last_match.map(|at| rope.char_to_line(at));
        *match_total = hits.len();
        *match_index = self
            .last_match
            .and_then(|at| hits.iter().position(|hit| hit.start == at))
            .map(|i| i + 1);
        if preview {
            let origin = *origin_pos;
            if let Some(at) = self.last_match {
                self.jump(at);
            } else {
                self.restore_position(origin);
            }
        }
        self.sync_search_markers();
    }
    pub(super) fn find(
        &mut self,
        query: &str,
        replacement: Option<&str>,
        all: bool,
        backward: bool,
    ) -> bool {
        let opts = SearchOptions::default();
        let rope = self.document().rope();
        if all {
            if let Some(text) = replacement
                && let Ok((result, count)) = search::replace_all(rope, query, text, opts)
                && count > 0
            {
                self.replace(0..self.document().len_chars(), &result);
            }
            return false;
        }
        let cursor = self.widget.selections().primary().head;
        let start = cursor + usize::from(replacement.is_none() && self.last_match == Some(cursor));
        let hit = if backward {
            search::find_prev(rope, query, cursor, opts)
        } else {
            search::find_next(rope, query, start, opts)
        };
        if let Ok(Some(hit)) = hit {
            if let Some(text) = replacement
                && hit.start == cursor
            {
                self.replace(hit, text);
            } else {
                self.last_match = Some(hit.start);
                self.jump(hit.start);
                return true;
            }
        }
        false
    }
    pub(in super::super) fn overlay_key(
        &mut self,
        mut overlay: SourceOverlay,
        key: KeyEvent,
    ) -> SourceEditorOutcome {
        if key.code == K::Esc {
            if let SourceOverlay::Find {
                origin_pos,
                checkpoint_recorded,
                mutated,
                ..
            } = overlay
            {
                if !mutated {
                    self.restore_position(origin_pos);
                }
                if !checkpoint_recorded {
                    self.pending_nav_checkpoint = None;
                }
                self.last_match = None;
                self.clear_search_markers();
            }
            return Keep;
        }
        let mut preview = false;
        let revision = self.revision();
        match &mut overlay {
            SourceOverlay::LanguagePicker { selected } => {
                self.language_key(*selected, key.code);
                return Keep;
            }
            SourceOverlay::Menu { selected } => match key.code {
                K::F(9) => return Keep,
                K::Up => *selected = (*selected + MENU.len() - 1) % MENU.len(),
                K::Down => *selected = (*selected + 1) % MENU.len(),
                K::Enter => {
                    let (_, _, code, mods) = MENU[*selected];
                    if code == K::F(12) {
                        return ToggleZen;
                    }
                    if code == K::Null {
                        self.overlay = Some(SourceOverlay::LanguagePicker { selected: 0 });
                        return Keep;
                    }
                    return self.handle_key(KeyEvent::new(code, mods));
                }
                _ => {}
            },
            SourceOverlay::Goto { input } => match key.code {
                K::Char(c) if c.is_ascii_digit() => input.push(c),
                K::Backspace => {
                    input.pop();
                }
                K::Enter => {
                    if let Ok(n) = input.parse::<usize>() {
                        self.pending_nav_checkpoint = Some(self.position());
                        self.restore_position(EditorPosition {
                            line: n.saturating_sub(1),
                            col: 0,
                            ..self.position()
                        });
                        self.reveal_cursor();
                        return Keep;
                    }
                }
                _ => {}
            },
            SourceOverlay::Find {
                query,
                replace,
                focus_replace,
                origin_pos,
                checkpoint_recorded,
                ..
            } => match (key.code, key.modifiers) {
                (K::Tab, _) if replace.is_some() => *focus_replace = !*focus_replace,
                (K::F(2), _) | (K::Char('s'), M::CONTROL) => {
                    self.overlay = Some(overlay);
                    return Save;
                }
                (K::F(10), _) => {
                    self.clear_search_markers();
                    return self.close();
                }
                (K::Enter | K::F(3) | K::Up, _) => {
                    let backward = key.code == K::Up
                        || (key.code == K::F(3) && key.modifiers.contains(M::SHIFT));
                    let replacement = if key.code == K::Enter {
                        replace.as_deref()
                    } else {
                        None
                    };
                    if self.find(query, replacement, false, backward) && !*checkpoint_recorded {
                        self.pending_nav_checkpoint = Some(*origin_pos);
                        *checkpoint_recorded = true;
                    }
                }
                (K::Char('a'), M::ALT) if replace.is_some() => {
                    self.find(query, replace.as_deref(), true, false);
                }
                (code @ (K::Char(_) | K::Backspace), M::NONE | M::SHIFT) => {
                    let field = if *focus_replace {
                        replace.as_mut().unwrap_or(query)
                    } else {
                        preview = true;
                        query
                    };
                    match code {
                        K::Char(c) => field.push(c),
                        K::Backspace => {
                            field.pop();
                        }
                        _ => {}
                    }
                }
                _ => {}
            },
        }
        if let SourceOverlay::Find { mutated, .. } = &mut overlay {
            *mutated |= self.revision() != revision;
        }
        self.overlay = Some(overlay);
        self.refresh_matches(preview);
        Keep
    }
}
