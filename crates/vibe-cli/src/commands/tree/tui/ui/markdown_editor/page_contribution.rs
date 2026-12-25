#![deny(unsafe_code)]
use super::*;
impl EditorShellContribution for MarkdownEditor {
    fn code_block_groups(&self, _: &str) -> Vec<RibbonGroupSpec> {
        super::super::super::editor_chrome::ribbon_tabs::markdown_context_tab(
            self.lang,
            ContextTabKind::CodeBlock,
        )
        .map_or_else(Vec::new, |t| t.groups)
    }
    fn region_start(&self) -> Option<usize> {
        self.fences.block(self.position().line).map(|r| r.start)
    }
    fn declare_language(&mut self, start: usize, lang: &str) -> bool {
        self.fences
            .block(self.position().line)
            .is_some_and(|r| r.start == start)
            && self.set_codeblock_language(lang)
    }
    fn focus_region(&self, caret: CaretContext) -> Option<std::ops::Range<usize>> {
        if let Some(region) = self.injection_at_caret() {
            return Some(region.lines);
        }
        let mut start = caret.line;
        let mut end = start + 1;
        if !self.line_text(start).trim().is_empty() {
            while start > 0 && !self.line_text(start - 1).trim().is_empty() {
                start -= 1;
            }
            while end < self.line_count() && !self.line_text(end).trim().is_empty() {
                end += 1;
            }
        }
        Some(start..end)
    }
    fn tabs(&self) -> Vec<RibbonTabSpec> {
        super::super::super::editor_chrome::ribbon_tabs::markdown_ribbon_tabs(
            self.lang,
            self.telegram_mode(),
            self.can_indent(),
        )
    }
    fn review_groups(&self) -> Vec<RibbonGroupSpec> {
        self.changes()
            .map(|p| {
                super::super::super::editor_chrome::ribbon_tabs::review_groups(
                    self.lang,
                    p.review_state(),
                )
            })
            .unwrap_or_default()
    }
    fn view_groups(&self) -> Vec<RibbonGroupSpec> {
        super::super::super::editor_chrome::ribbon_tabs::markdown_view_groups(self.lang)
    }
    fn context_tab(&self, _: CaretContext) -> Option<(ContextTabKind, RibbonTabSpec)> {
        self.context_ribbon()
    }
    fn outline(&self) -> Vec<OutlineNode> {
        self.section_tree()
    }
    fn ruler_markers(&self, _: CaretContext) -> Vec<RulerMarker> {
        if let Some(markers) = self.injection_ruler_markers() {
            return markers;
        }
        use unicode_width::UnicodeWidthStr;
        let mut result = Vec::new();
        let mut add = |kind, col: usize, action| {
            result.push(RulerMarker {
                kind,
                column: col.min(u16::MAX as usize) as u16,
                action,
            })
        };
        let line = self.line_text(self.cursor_row);
        if self.fences.block(self.cursor_row).is_none() {
            if self.in_table() {
                for pipe in super::super::table_ops::pipes(&line) {
                    add(
                        RulerMarkerKind::TableColumn,
                        line[..pipe].width(),
                        Some("vibe.markdown.editor/table.format"),
                    );
                }
            } else if let Some((n, _)) = super::super::editing::marker(&line)
                && !line.trim_start().starts_with('>')
            {
                add(
                    RulerMarkerKind::ListBullet,
                    line.len() - line.trim_start().len(),
                    Some("vibe.markdown.editor/indent"),
                );
                add(
                    RulerMarkerKind::ListText,
                    n,
                    Some("vibe.markdown.editor/indent"),
                );
            }
        }
        if let Some(guide) = *self.cached_manual_wrap_col.get_or_init(|| {
            let mut previous = None;
            let mut guide = 0;
            for row in 0..self.line_count().min(200) {
                let line = self.line_text(row);
                if !self.prose_line(row) || line.contains("://") {
                    previous = None;
                    continue;
                }
                if let Some(width) = previous {
                    guide = guide.max(width);
                }
                previous = Some(line.trim_end().width());
            }
            (guide > 0).then_some(guide.min(u16::MAX as usize) as u16)
        }) {
            add(RulerMarkerKind::ManualWrap, usize::from(guide), None);
        }
        result
    }
    fn prose(&self) -> bool {
        true
    }
    fn wrap_policy(&self) -> WrapPolicy {
        if self.injection_at_caret().is_some() {
            WrapPolicy::Code {
                continuation_indent: 4,
            }
        } else {
            WrapPolicy::Prose
        }
    }
    fn changes(&self) -> Option<&dyn ChangeProvider> {
        if self.zen {
            None
        } else {
            self.page.live_changes.as_deref()
        }
    }
    fn left_lanes(&self) -> LaneSet {
        let mut lanes = if matches!(self.mode, PreviewMode::Source | PreviewMode::Split) {
            LaneSet::numbered(self.line_count())
        } else {
            LaneSet::default()
        };
        if lanes.line_number_digits > 0 {
            lanes.line_number_digits = lanes.line_number_digits.max(self.page.chrome.digits);
        }
        lanes.change = !self.zen && self.page.live_changes.is_some();
        lanes.checkbox = lanes.change
            && !matches!(self.mode, PreviewMode::Reading)
            && self
                .page
                .live_changes
                .as_ref()
                .is_some_and(|p| p.review_state().changelists);
        lanes
    }
    fn markup_levels(&self) -> (Vec<MarkupLevel>, usize) {
        use MarkupVisibility::*;
        (
            vec![
                MarkupLevel {
                    id: "reading",
                    label_en: "Reading",
                    label_ru: "Чтение",
                    visibility: Hidden,
                },
                MarkupLevel {
                    id: "live",
                    label_en: "Live",
                    label_ru: "Живой",
                    visibility: AtCaret,
                },
                MarkupLevel {
                    id: "source",
                    label_en: "Source",
                    label_ru: "Исходник",
                    visibility: All,
                },
            ],
            match self.mode {
                PreviewMode::Reading => 0,
                PreviewMode::Live => 1,
                _ => 2,
            },
        )
    }
    fn feed_problems(&self, bus: &mut super::super::super::editor_chrome::problems::ProblemBus) {
        bus.clear_source("telegram");
        if let Some(report) = self.diagnostics().filter(|_| self.telegram_mode()) {
            bus.telegram(report, self.lang);
        }
    }
    fn telegram_meter(&self) -> Option<(usize, usize, usize)> {
        self.diagnostics()
            .filter(|_| self.telegram_mode())
            .map(|r| (r.rendered_utf16, r.limit_utf16, r.issues.len()))
    }
    fn status_segments(&self) -> Vec<StatusSegment> {
        let mut segments = Vec::new();
        if let Some(lang) = self.active_injection_lang() {
            segments.push(StatusSegment {
                id: status_id::LANGUAGE,
                label: format!("Markdown › {lang}"),
                compact: Some(lang),
                drop_rank: drop_rank::NEVER,
                action: None,
            });
        }
        if let Some(strip) = self.reading_selection_strip(false) {
            segments.push(StatusSegment {
                id: "reading.selection",
                label: strip.clone(),
                compact: Some(strip),
                drop_rank: drop_rank::NEVER,
                action: None,
            });
        } else {
            let labels = [
                self.lang.tr("Read", "Чтение"),
                self.lang.tr("Live", "Живой"),
                self.lang.tr("Source", "Исходник"),
                self.lang.tr("Split", "Рядом"),
            ];
            let active = match self.mode {
                PreviewMode::Reading => 0,
                PreviewMode::Live => 1,
                PreviewMode::Source => 2,
                PreviewMode::Split => 3,
            };
            segments.push(StatusSegment {
                label: labels.join(" "),
                compact: Some(labels[active].into()),
                id: "modes",
                drop_rank: drop_rank::MODES,
                action: None,
            });
        }
        segments.extend(self.page.chrome.caret.clone());
        segments.extend(self.page.chrome.segment.clone());
        segments
    }
    fn keybar_slots(&self) -> Vec<KeybarSlot> {
        let l = self.lang;
        [
            (3, "view", l.tr("Mode", "Режим")),
            (4, "split", l.tr("Split", "Рядом")),
            (7, "find", l.tr("Find", "Поиск")),
            (9, "menu", l.tr("Menu", "Меню")),
        ]
        .into_iter()
        .map(|(number, action, label)| KeybarSlot {
            number,
            action,
            label: label.into(),
        })
        .collect()
    }
}

impl MarkdownEditor {
    pub(crate) fn reading_selection_strip(&self, ascii: bool) -> Option<String> {
        if self.mode != PreviewMode::Reading
            || self.selection().is_none()
            || self.edit_range().is_empty()
        {
            return None;
        }
        let strip = self.lang.tr(
            "d Pocket · w quote · c copy · Shift+C screen copy",
            "В — в Карман · Ц — цитировать · С — копировать · Shift+С — как на экране",
        );
        Some(if ascii {
            strip.replace(['—', '·'], "-")
        } else {
            strip.to_owned()
        })
    }
}
