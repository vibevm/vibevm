#![deny(unsafe_code)]
use super::super::editor_chrome::contribution::*;
use super::{MarkdownEditor, PreviewMode, editing::byte_at};
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MarkdownRequest {
    Open(String),
    EditLink(String, String),
    Language(String),
}
struct Link {
    span: Range<usize>,
    label: String,
    target: String,
}
impl MarkdownEditor {
    pub(crate) fn take_markdown_request(&mut self) -> Option<MarkdownRequest> {
        self.host_request.take()
    }
    fn link(&self) -> Option<Link> {
        let line = self.line_text(self.cursor_row);
        let byte = byte_at(&line, self.cursor_col);
        for (start, _) in line.match_indices('[').take_while(|(i, _)| *i <= byte) {
            if line[..start].ends_with(['!', '\\']) {
                continue;
            }
            let Some((label, rest)) = line[start + 1..].split_once("](") else {
                continue;
            };
            if label.contains(['[', ']']) {
                continue;
            }
            let mut depth = 0;
            let mut escape = false;
            for (i, c) in rest.char_indices() {
                if escape {
                    escape = false;
                    continue;
                }
                match c {
                    '\\' => escape = true,
                    '(' => depth += 1,
                    ')' if depth > 0 => depth -= 1,
                    ')' => {
                        let end = line.len() - rest.len() + i + 1;
                        if byte < end {
                            return Some(Link {
                                span: start..end,
                                label: label.into(),
                                target: rest[..i].into(),
                            });
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }
        None
    }
    pub(crate) fn active_context_kind(&self) -> Option<ContextTabKind> {
        if self.fences.block(self.cursor_row).is_some() {
            Some(ContextTabKind::CodeBlock)
        } else if self.link().is_some() {
            Some(ContextTabKind::Link)
        } else if self.in_table() {
            Some(ContextTabKind::Table)
        } else {
            None
        }
    }
    pub(super) fn context_ribbon(&self) -> Option<(ContextTabKind, RibbonTabSpec)> {
        use ContextTabKind::*;
        let kind = self.active_context_kind()?;
        let (en, ru, actions): (_, _, &[&'static str]) = match kind {
            Table => (
                "Table",
                "Таблица",
                &[
                    "vibe.markdown.editor/table.row.above",
                    "vibe.markdown.editor/table.row.below",
                    "vibe.markdown.editor/table.col.left",
                    "vibe.markdown.editor/table.col.right",
                    "vibe.markdown.editor/table.delete.row",
                    "vibe.markdown.editor/table.delete.col",
                    "vibe.markdown.editor/table.delete",
                    "vibe.markdown.editor/table.align.left",
                    "vibe.markdown.editor/table.align.center",
                    "vibe.markdown.editor/table.align.right",
                    "vibe.markdown.editor/table.format",
                ],
            ),
            CodeBlock => (
                "Code block",
                "Блок кода",
                &[
                    "vibe.markdown.editor/codeblock.language",
                    "vibe.markdown.editor/codeblock.copy",
                    "vibe.markdown.editor/codeblock.unwrap",
                ],
            ),
            Link => (
                "Link",
                "Ссылка",
                &[
                    "vibe.markdown.editor/link.edit",
                    "vibe.markdown.editor/link.open",
                    "vibe.markdown.editor/link.remove",
                ],
            ),
            _ => return None,
        };
        let label = self.lang.tr(en, ru).to_string();
        let commands = actions
            .iter()
            .zip("qwertyuiopa".chars().zip("йцукенгшзфы".chars()))
            .map(|(&action, (physical, ru))| RibbonCommandSpec {
                action,
                keytip: KeyTip { physical, ru },
                kind: RibbonItemKind::Button,
                pressed: false,
                disabled_reason: None,
            })
            .collect();
        Some((
            kind,
            RibbonTabSpec {
                label: label.clone(),
                keytip: None,
                groups: vec![RibbonGroupSpec { label, commands }],
            },
        ))
    }
    fn replace_link(&mut self, span: Range<usize>, replacement: &str) {
        let line = self.line_text(self.cursor_row);
        let base = self.doc.line_to_char(self.cursor_row);
        let start = base + line[..span.start].chars().count();
        let end = base + line[..span.end].chars().count();
        self.apply_doc_edit(start..end, replacement);
        (self.cursor_row, self.cursor_col) = self.doc.line_col(start);
        self.ensure_visible();
    }
    pub(crate) fn edit_link(&mut self, label: &str, url: &str) -> bool {
        if self.mode == PreviewMode::Reading || self.fences.block(self.cursor_row).is_some() {
            return false;
        }
        let Some(link) = self.link() else {
            return false;
        };
        self.replace_link(link.span, &format!("[{label}]({url})"));
        true
    }
    fn fence_header(&self, start: usize) -> (String, String) {
        let line = self.line_text(start);
        let rest = line.trim_start().trim_start_matches(['`', '~']);
        (line[..line.len() - rest.len()].into(), rest.trim().into())
    }
    pub(crate) fn set_codeblock_language(&mut self, language: &str) -> bool {
        if self.mode == PreviewMode::Reading || language.contains(['\n', '\r', '`']) {
            return false;
        }
        let Some(block) = self.fences.block(self.cursor_row) else {
            return false;
        };
        let (prefix, _) = self.fence_header(block.start);
        self.replace_rows(
            block.start..block.start + 1,
            &format!("{prefix}{language}"),
            (self.cursor_row, self.cursor_col),
        );
        true
    }
    pub(super) fn context_action(&mut self, id: &str) -> bool {
        if let Some(block) = self.fences.block(self.cursor_row) {
            if id == "codeblock.language" {
                self.host_request =
                    Some(MarkdownRequest::Language(self.fence_header(block.start).1));
                return true;
            }
            if block.end > self.line_count() {
                return false;
            }
            let text = (block.start + 1..block.end - 1)
                .map(|r| self.line_text(r))
                .collect::<Vec<_>>()
                .join("\n");
            match id {
                "codeblock.copy" => {
                    self.clipboard = text;
                    self.publish_clipboard();
                }
                "codeblock.unwrap" => {
                    let row = self.cursor_row.saturating_sub(1).max(block.start);
                    self.replace_rows(block, &text, (row, self.cursor_col));
                }
                _ => return false,
            }
        } else if let Some(link) = self.link() {
            match id {
                "link.edit" => {
                    self.host_request = Some(MarkdownRequest::EditLink(link.label, link.target))
                }
                "link.open" => self.host_request = Some(MarkdownRequest::Open(link.target)),
                "link.remove" => self.replace_link(link.span, &link.label),
                _ => return false,
            }
        } else {
            return false;
        }
        true
    }
}
