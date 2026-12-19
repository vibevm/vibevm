#![deny(unsafe_code)]
use super::{Buffer, Rect, SourceEditor, Theme};
use crate::commands::{
    tree::tui::{
        settings::page_prefs::PagePrefs,
        ui::editor_chrome::{contribution::*, doc_store::DocStore, height_plan, sheet},
    },
    workspace_tui::tui_store::TuiStoreLayout,
};
use std::path::Path;

fn command(
    action: &'static str,
    physical: char,
    ru: char,
    toggle: Option<bool>,
) -> RibbonCommandSpec {
    RibbonCommandSpec {
        action,
        keytip: KeyTip { physical, ru },
        kind: if toggle.is_some() {
            RibbonItemKind::Toggle
        } else {
            RibbonItemKind::Button
        },
        pressed: toggle.unwrap_or(false),
        disabled_reason: None,
    }
}
impl EditorShellContribution for SourceEditor {
    fn wrap_policy(&self) -> WrapPolicy {
        WrapPolicy::Code {
            continuation_indent: 4,
        }
    }
    fn tabs(&self) -> Vec<RibbonTabSpec> {
        let l = self.lang;
        vec![RibbonTabSpec {
            label: l.tr("Code", "Код").into(),
            keytip: Some(KeyTip {
                physical: 'K',
                ru: 'Л',
            }),
            groups: vec![
                RibbonGroupSpec {
                    label: l.tr("Clipboard", "Буфер обмена").into(),
                    commands: vec![
                        command("copy", 'C', 'С', None),
                        command("cut", 'X', 'Ч', None),
                        command("paste", 'V', 'М', None),
                    ],
                },
                RibbonGroupSpec {
                    label: l.tr("Lines", "Строки").into(),
                    commands: vec![
                        command("duplicate.line", 'D', 'В', None),
                        command("delete.line", 'L', 'Д', None),
                    ],
                },
                RibbonGroupSpec {
                    label: l.tr("Find", "Поиск").into(),
                    commands: vec![
                        command("find", 'F', 'А', None),
                        command("replace", 'R', 'К', None),
                    ],
                },
                RibbonGroupSpec {
                    label: l.tr("Navigate", "Переход").into(),
                    commands: vec![
                        command("goto.line", 'G', 'П', None),
                        command("back", 'B', 'И', None),
                        command("forward", 'N', 'Т', None),
                    ],
                },
            ],
        }]
    }
    fn view_groups(&self) -> Vec<RibbonGroupSpec> {
        vec![
            RibbonGroupSpec {
                label: self.lang.tr("Line numbers", "Номера строк").into(),
                commands: vec![command(
                    "toggle.line.numbers",
                    'L',
                    'Д',
                    Some(self.show_line_numbers),
                )],
            },
            RibbonGroupSpec {
                label: self.lang.tr("Minimap", "Мини-карта").into(),
                commands: vec![command(
                    "toggle.minimap",
                    'M',
                    'Ь',
                    Some(self.minimap_visible),
                )],
            },
        ]
    }
    fn status_segments(&self) -> Vec<StatusSegment> {
        let tabs = self
            .document()
            .line_text(self.position().line)
            .starts_with('\t');
        [
            self.syntax_status_label(false),
            if tabs {
                self.lang.tr("Tabs: 4", "Табуляция: 4")
            } else {
                self.lang.tr("Spaces: 4", "Пробелы: 4")
            }
            .into(),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, label)| StatusSegment {
            label,
            compact: None,
            order: StatusDropOrder::Modes,
            action: (i == 0).then_some("syntax.language"),
        })
        .collect()
    }
    fn ruler_markers(&self, caret: CaretContext) -> Vec<RulerMarker> {
        let n = self
            .document()
            .line_text(caret.line)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .fold(0u16, |n, c| {
                n.saturating_add(if c == '\t' { 4 - n % 4 } else { 1 })
            });
        (4..=n)
            .step_by(4)
            .map(|column| RulerMarker {
                column,
                kind: RulerMarkerKind::Indent,
                action: None,
            })
            .collect()
    }
}
impl SourceEditor {
    pub(in super::super) fn set_page(
        &mut self,
        prefs: &PagePrefs,
        doc_path: Option<&Path>,
        store: Option<&DocStore>,
    ) {
        self.prefs.page = *prefs;
        self.widget.set_page(prefs, doc_path, store);
        self.sync_syntax_decorations();
    }
    pub(in super::super) fn set_page_in(
        &mut self,
        prefs: &PagePrefs,
        path: &Path,
        layout: &TuiStoreLayout,
    ) {
        self.prefs.page = *prefs;
        self.widget.set_page_in(prefs, path, layout);
        self.sync_syntax_decorations();
    }
    pub(in super::super) fn update_page_prefs(&mut self, prefs: &PagePrefs) {
        self.prefs.page = *prefs;
        self.widget.update_page_prefs(prefs);
    }
    pub(in super::super) fn set_code_width(&mut self, width: u16) -> bool {
        self.widget.set_code_width(width)
    }
    #[cfg(test)]
    pub(in super::super) fn widget(
        &self,
    ) -> &crate::commands::tree::tui::ui::editor::TextEditorWidget {
        &self.widget
    }
    pub(super) fn page_body(
        &mut self,
        body: Rect,
        h: u16,
        slot: u16,
        buf: &mut Buffer,
        theme: &Theme,
    ) -> (Rect, Rect) {
        if !self.widget.page().enabled {
            return (
                body,
                Rect::new(body.right() - slot, body.y, slot, body.height),
            );
        }
        let p = self.widget.page().prefs;
        let [left, right, top, bottom] = p.padding();
        let air = height_plan::plan(
            h,
            p.shell.ribbon,
            p.shell.ruler,
            top,
            bottom,
            self.overlay.is_some(),
            false,
        );
        let plan = sheet::plan(
            body,
            sheet::SheetSpec {
                code: self.show_line_numbers,
                pad_left: left,
                gutter: self.widget.gutter_width(theme),
                right_slot: slot,
                text_width: p.code_width,
                sheet_left_offset: p.sheet_left_offset,
                sheet_right_offset: p.sheet_right_offset,
                pad_right: right,
                pad_top: air.top,
                pad_bottom: air.bottom,
                ..Default::default()
            },
        );
        for y in body.y..body.bottom() {
            for x in body.x..body.right() {
                let cell = &mut buf[(x, y)];
                cell.reset();
                cell.set_style(if plan.page.contains((x, y).into()) {
                    theme.page()
                } else {
                    theme.canvas()
                });
            }
        }
        self.widget.set_sheet(Some(plan.pad_right));
        (
            Rect::new(
                plan.page.x + plan.pad_left,
                plan.text.y,
                plan.page.width - plan.pad_left,
                plan.text.height,
            ),
            plan.right_slot,
        )
    }
    pub(super) fn reveal_cursor(&mut self) {
        if self.widget.page().enabled {
            self.widget.resume_follow();
            return;
        }
        let pos = self.position();
        let height = usize::from(self.last_minimap_rect.height.max(1));
        self.widget.set_scroll_top(
            pos.scroll_top
                .clamp((pos.line + 1).saturating_sub(height), pos.line),
        );
    }
}

use super::{MinimapCapabilities, RightMarginProvider, SourceOverlay, chrome};
impl SourceEditor {
    pub(in super::super) fn render_live(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        label: &dyn Fn(&str, &str) -> String,
    ) {
        self.key_hits.clear();
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let mut body = if self.zen {
            self.draw_prompt(area, buf, theme)
        } else {
            self.draw_chrome(area, buf, theme, label)
        };
        if !self.zen {
            self.capabilities = MinimapCapabilities {
                area_width: area.width,
                supports_braille: true,
                tier: theme.tier(),
            };
            let margin = self.margin();
            let width = margin.width(theme).min(body.width);
            let first_frame = self.last_minimap_rect.height == 0;
            let (pane, minimap) = self.page_body(body, area.height, width, buf, theme);
            body = pane;
            self.last_minimap_rect = minimap;
            self.widget.set_right_margin(Box::new(margin));
            let resized = self.last_body_rect.height != body.height;
            self.last_body_rect = body;
            if resized && !self.search_hit_lines.is_empty() {
                self.sync_search_markers();
            }
            if first_frame && !self.viewport_restored {
                self.reveal_cursor();
            }
            self.viewport_restored = false;
        } else {
            body = self.page_body(body, area.height, 0, buf, theme).0;
            self.last_minimap_rect = Rect::default();
            self.last_body_rect = body;
        }
        self.widget.draw(body, theme, buf);
        self.sync_syntax_viewport();
        if !self.zen && !self.widget.page().enabled {
            chrome::fill_gaps(area, buf, theme);
        }
        if let Some(SourceOverlay::Menu { selected }) = self.overlay {
            self.draw_menu(area, buf, theme, selected, label);
        } else if let Some(SourceOverlay::LanguagePicker { selected }) = self.overlay {
            self.draw_language_picker(area, buf, theme, selected);
        }
    }
}
