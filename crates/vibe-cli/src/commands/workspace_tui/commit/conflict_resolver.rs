//! Pure in-memory three-way resolution; persistence belongs to the caller.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{CommitMessageBuf, Theme, UiLang, clean_text};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};
use std::cell::Cell;
use vibe_wt::git_client::{
    ChunkKind, ConflictFileKind, ConflictResolution, ConflictSide, ThreeWayFile,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolverLayout {
    ThreeColumn,
    TwoColumn,
    OneColumn,
}
impl ResolverLayout {
    pub fn for_width(width: u16) -> Self {
        match width {
            120.. => Self::ThreeColumn,
            64.. => Self::TwoColumn,
            _ => Self::OneColumn,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolverChunkKind {
    Common,
    OursOnly,
    TheirsOnly,
    BothSame,
    Conflict,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolverChunk {
    pub id: usize,
    pub kind: ResolverChunkKind,
    pub ours: Vec<String>,
    pub theirs: Vec<String>,
    pub result: Vec<String>,
    pub resolved: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolverAction {
    Handled,
    SaveResolved(Vec<String>),
    ChooseWhole(ConflictResolution),
    Close,
}
pub struct ConflictResolverModal {
    pub(super) rel_path: String,
    kind: ConflictFileKind,
    eol: String,
    has_trailing_eol: bool,
    ours_label: String,
    theirs_label: String,
    chunks: Vec<ResolverChunk>,
    cursor: usize,
    pane: usize,
    compare_theirs: bool,
    editor: Option<CommitMessageBuf>,
    notice: Option<String>,
    last_layout: Cell<ResolverLayout>,
}
impl ConflictResolverModal {
    pub fn new(
        rel_path: String,
        ours_label: String,
        theirs_label: String,
        chunks: Vec<ResolverChunk>,
    ) -> Self {
        Self {
            kind: ConflictFileKind::BothModified,
            eol: String::from("\n"),
            has_trailing_eol: false,
            rel_path,
            ours_label,
            theirs_label,
            chunks,
            cursor: 0,
            pane: 1,
            compare_theirs: false,
            editor: None,
            notice: None,
            last_layout: Cell::new(ResolverLayout::ThreeColumn),
        }
    }
    pub fn from_three_way(file: &ThreeWayFile, ours_label: String, theirs_label: String) -> Self {
        let chunks = file
            .chunks
            .iter()
            .map(|c| ResolverChunk {
                id: c.id,
                kind: match c.kind {
                    ChunkKind::Common => ResolverChunkKind::Common,
                    ChunkKind::OursOnly => ResolverChunkKind::OursOnly,
                    ChunkKind::TheirsOnly => ResolverChunkKind::TheirsOnly,
                    ChunkKind::BothSame => ResolverChunkKind::BothSame,
                    ChunkKind::Conflict => ResolverChunkKind::Conflict,
                },
                ours: c.ours.clone(),
                theirs: c.theirs.clone(),
                result: c.result.clone(),
                resolved: c.resolved,
            })
            .collect();
        let mut modal = Self::new(file.rel_path.clone(), ours_label, theirs_label, chunks);
        modal.kind = file.kind;
        modal.eol = file.eol.clone();
        modal.has_trailing_eol = file.has_trailing_eol;
        modal.cursor = modal.chunks.iter().position(|c| !c.resolved).unwrap_or(0);
        modal
    }
    pub(super) fn resolved_bytes(&self, lines: &[String]) -> Vec<u8> {
        let mut text = lines.join(&self.eol);
        if self.has_trailing_eol && !lines.is_empty() {
            text.push_str(&self.eol);
        }
        text.into_bytes()
    }
    fn whole_description(&self, l: UiLang) -> Option<&str> {
        Some(match self.kind {
            ConflictFileKind::ModifyDelete {
                kept_side: ConflictSide::Ours,
            } => l.tr(
                "Modify/delete: theirs deleted the file",
                "Изменение/удаление: их сторона удалила файл",
            ),
            ConflictFileKind::ModifyDelete {
                kept_side: ConflictSide::Theirs,
            } => l.tr(
                "Modify/delete: ours deleted the file",
                "Изменение/удаление: наша сторона удалила файл",
            ),
            ConflictFileKind::Binary => l.tr(
                "Binary conflict: choose a whole file",
                "Двоичный конфликт: выберите файл целиком",
            ),
            ConflictFileKind::Special => l.tr(
                "Special conflict (symlink or submodule): choose a side",
                "Особый конфликт (ссылка или подмодуль): выберите сторону",
            ),
            _ => return None,
        })
    }
    pub fn unresolved_chunks(&self) -> usize {
        self.chunks.iter().filter(|c| !c.resolved).count()
    }
    pub fn unresolved_conflicts(&self) -> usize {
        self.chunks
            .iter()
            .filter(|c| !c.resolved && c.kind == ResolverChunkKind::Conflict)
            .count()
    }
    pub fn apply_non_conflicting(&mut self) -> usize {
        let mut count = 0;
        for c in self.chunks.iter_mut().filter(|c| !c.resolved) {
            c.result = match c.kind {
                ResolverChunkKind::OursOnly | ResolverChunkKind::BothSame => c.ours.clone(),
                ResolverChunkKind::TheirsOnly => c.theirs.clone(),
                _ => continue,
            };
            c.resolved = !has_markers(&c.result);
            count += usize::from(c.resolved);
        }
        count
    }
    fn save(&mut self, lang: UiLang) -> ResolverAction {
        if self.unresolved_chunks() != 0 || self.chunks.iter().any(|c| has_markers(&c.result)) {
            self.notice = Some(
                lang.tr(
                    "Resolve remaining changes first",
                    "Сначала разрешите оставшиеся изменения",
                )
                .into(),
            );
            ResolverAction::Handled
        } else {
            ResolverAction::SaveResolved(
                self.chunks.iter().flat_map(|c| c.result.clone()).collect(),
            )
        }
    }
    fn choose(&mut self, choice: u8) {
        if let Some(c) = self.chunks.get_mut(self.cursor) {
            c.result = match choice {
                0 => c.ours.clone(),
                1 => c.theirs.clone(),
                _ => c.ours.iter().chain(&c.theirs).cloned().collect(),
            };
            c.resolved = !has_markers(&c.result);
        }
    }
    fn jump(&mut self, forward: bool) {
        let len = self.chunks.len();
        for step in 1..=len {
            let i = if forward {
                (self.cursor + step) % len
            } else {
                (self.cursor + len - step) % len
            };
            if !self.chunks[i].resolved {
                self.cursor = i;
                break;
            }
        }
    }
    pub fn handle_key(&mut self, key: KeyEvent, lang: UiLang) -> ResolverAction {
        if key.kind != KeyEventKind::Press {
            return ResolverAction::Handled;
        }
        if self.whole_description(lang).is_some() {
            return match (key.code, key.modifiers) {
                (K::Esc, M::NONE) => ResolverAction::Close,
                (K::Char('1'), M::NONE) => {
                    ResolverAction::ChooseWhole(ConflictResolution::AcceptOurs)
                }
                (K::Char('2'), M::NONE) => {
                    ResolverAction::ChooseWhole(ConflictResolution::AcceptTheirs)
                }
                (K::Char('d'), M::NONE)
                    if matches!(self.kind, ConflictFileKind::ModifyDelete { .. }) =>
                {
                    ResolverAction::ChooseWhole(ConflictResolution::DeleteFile)
                }
                _ => ResolverAction::Handled,
            };
        }
        if let Some(mut editor) = self.editor.take() {
            if key.code == K::Esc || (key.code == K::Char('e') && key.modifiers == M::CONTROL) {
                let c = &mut self.chunks[self.cursor];
                c.result = editor.lines;
                c.resolved = !has_markers(&c.result);
                if !c.resolved {
                    self.notice = Some(
                        lang.tr(
                            "Remove conflict markers first",
                            "Сначала удалите маркеры конфликта",
                        )
                        .into(),
                    );
                }
            } else if key.code == K::Char('s') && key.modifiers == M::CONTROL {
                self.notice = Some(
                    lang.tr(
                        "Finish editing with Esc first",
                        "Сначала завершите правку клавишей Esc",
                    )
                    .into(),
                );
                self.editor = Some(editor);
            } else {
                editor.key(key);
                self.editor = Some(editor);
            }
            return ResolverAction::Handled;
        }
        if key.modifiers == M::CONTROL && key.code == K::Char('s') {
            return self.save(lang);
        }
        if key.modifiers != M::NONE && key.modifiers != M::SHIFT {
            return ResolverAction::Handled;
        }
        self.notice = None;
        match key.code {
            K::Esc => return ResolverAction::Close,
            K::Enter => return self.save(lang),
            K::Up => self.cursor = self.cursor.saturating_sub(1),
            K::Down => self.cursor = (self.cursor + 1).min(self.chunks.len().saturating_sub(1)),
            K::Char('n') => self.jump(true),
            K::Char('p') => self.jump(false),
            K::Char('s') if self.last_layout.get() == ResolverLayout::TwoColumn => {
                self.compare_theirs = !self.compare_theirs
            }
            K::Char(c @ '1'..='3') if self.last_layout.get() == ResolverLayout::OneColumn => {
                self.pane = c as usize - '1' as usize
            }
            K::Char('1' | 'a') => self.choose(0),
            K::Char('2' | 'b') => self.choose(1),
            K::Char('3') => self.choose(2),
            K::Char('A') => {
                self.apply_non_conflicting();
            }
            K::Char('e') => {
                if let Some(c) = self.chunks.get_mut(self.cursor) {
                    let mut editor = CommitMessageBuf::default();
                    editor.lines = if c.result.is_empty() {
                        vec![String::new()]
                    } else {
                        c.result.clone()
                    };
                    self.pane = 1;
                    self.editor = Some(editor);
                }
            }
            _ => {}
        }
        ResolverAction::Handled
    }
    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        ratatui_widgets::clear::Clear.render(area, buf);
        let layout = ResolverLayout::for_width(area.width);
        self.last_layout.set(layout);
        if area.height < 14 {
            Paragraph::new(lang.tr(
                "Terminal too short (need >= 14 rows)",
                "Экран слишком низкий (нужно >= 14 строк)",
            ))
            .style(theme.warning())
            .render(area, buf);
            return;
        }
        let header = format!(
            "{} · {}: {} · {}: {}",
            clean_text(&self.rel_path),
            lang.tr("Conflicts", "Конфликты"),
            self.unresolved_conflicts(),
            lang.tr("Remaining", "Осталось"),
            self.unresolved_chunks()
        );
        Paragraph::new(header)
            .style(theme.title())
            .render(Rect::new(area.x, area.y, area.width, 1), buf);
        if let Some(description) = self.whole_description(lang) {
            let mut lines = vec![
                Line::raw(description),
                Line::raw(lang.tr(
                    "1: Keep ours · 2: Keep theirs · Esc: close",
                    "1: Оставить наше · 2: Оставить их · Esc: закрыть",
                )),
            ];
            if matches!(self.kind, ConflictFileKind::ModifyDelete { .. }) {
                lines.push(Line::raw(lang.tr("d: Delete file", "d: Удалить файл")));
            }
            Paragraph::new(lines).render(
                Rect::new(area.x, area.y + 2, area.width, area.height - 2),
                buf,
            );
            return;
        }
        let one = layout == ResolverLayout::OneColumn;
        if one {
            let labels = [
                lang.tr("Ours", "Наше"),
                lang.tr("Result", "Результат"),
                lang.tr("Theirs", "Их"),
            ];
            let tabs = labels
                .iter()
                .enumerate()
                .map(|(i, s)| format!("[{}:{s}{}]", i + 1, if self.pane == i { "*" } else { "" }))
                .collect::<Vec<_>>()
                .join(" ");
            Paragraph::new(tabs).render(Rect::new(area.x, area.y + 1, area.width, 1), buf);
        }
        let top = 1 + u16::from(one);
        let body = Rect::new(area.x, area.y + top, area.width, area.height - top - 2);
        let panes = match layout {
            ResolverLayout::ThreeColumn => vec![0, 1, 2],
            ResolverLayout::TwoColumn => vec![1, if self.compare_theirs { 2 } else { 0 }],
            ResolverLayout::OneColumn => vec![self.pane],
        };
        let n = panes.len() as u16;
        for (i, pane) in panes.into_iter().enumerate() {
            let start = body.width * i as u16 / n;
            let end = body.width * (i as u16 + 1) / n;
            self.draw_pane(
                Rect::new(body.x + start, body.y, end - start, body.height),
                buf,
                theme,
                lang,
                pane,
                area.width >= 76,
            );
        }
        Paragraph::new(self.notice.as_deref().unwrap_or(""))
            .style(theme.warning())
            .render(Rect::new(area.x, area.bottom() - 2, area.width, 1), buf);
        let hint = if self.editor.is_some() {
            lang.tr(
                "Edit result · Esc: finish · Enter: new line",
                "Правка результата · Esc: готово · Enter: новая строка",
            )
        } else if layout == ResolverLayout::OneColumn {
            lang.tr(
                "1/2/3: panes · a/b: accept · e: edit · Ctrl+S: save",
                "1/2/3: панели · a/b: принять · e: правка · Ctrl+S: сохранить",
            )
        } else if layout == ResolverLayout::TwoColumn {
            lang.tr(
                "s: switch side · a/b/3: accept · A: auto · e: edit · Ctrl+S: save",
                "s: сменить сторону · a/b/3: принять · A: авто · e: правка · Ctrl+S: сохранить",
            )
        } else {
            lang.tr("n/p: unresolved · a/b/3: accept · A: auto · e: edit · Ctrl+S: save · Esc: close", "n/p: нерешённые · a/b/3: принять · A: авто · e: правка · Ctrl+S: сохранить · Esc: закрыть")
        };
        Paragraph::new(hint)
            .style(theme.dim())
            .render(Rect::new(area.x, area.bottom() - 1, area.width, 1), buf);
    }
    fn draw_pane(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        pane: usize,
        numbers: bool,
    ) {
        let title = match pane {
            0 => format!(
                "{} · {}",
                lang.tr("Ours", "Наше"),
                clean_text(&self.ours_label)
            ),
            2 => format!(
                "{} · {}",
                lang.tr("Theirs", "Их"),
                clean_text(&self.theirs_label)
            ),
            _ => lang.tr("Result", "Результат").into(),
        };
        let block = Block::bordered().title(title).border_style(if pane == 1 {
            theme.accent()
        } else {
            theme.border()
        });
        let inner = block.inner(area);
        block.render(area, buf);
        let mut lines = vec![];
        let mut number = 0;
        let mut selected_row = 0;
        for (i, c) in self.chunks.iter().enumerate() {
            if i == self.cursor {
                selected_row = lines.len();
            }
            let text = match pane {
                0 => &c.ours,
                2 => &c.theirs,
                _ => self
                    .editor
                    .as_ref()
                    .filter(|_| i == self.cursor)
                    .map_or(&c.result, |e| &e.lines),
            };
            lines.push(Line::styled(
                format!(
                    "{} #{} {}",
                    if i == self.cursor { ">" } else { " " },
                    c.id,
                    if c.resolved { "[x]" } else { "[ ]" }
                ),
                if i == self.cursor {
                    theme.row_selection()
                } else {
                    theme.dim()
                },
            ));
            for (row, s) in text.iter().enumerate() {
                number += 1;
                let mut s = clean_text(s);
                if pane == 1 && i == self.cursor {
                    if let Some(e) = self.editor.as_ref().filter(|e| e.row == row) {
                        let at = s.char_indices().nth(e.col).map_or(s.len(), |(b, _)| b);
                        s.insert(at, '|');
                        selected_row = lines.len();
                    }
                }
                lines.push(Line::raw(if numbers {
                    format!("{number:>4} {s}")
                } else {
                    s
                }));
            }
        }
        let scroll = selected_row.saturating_sub(inner.height.saturating_sub(2) as usize);
        Paragraph::new(lines.into_iter().skip(scroll).collect::<Vec<_>>()).render(inner, buf);
    }
}
fn has_markers(lines: &[String]) -> bool {
    lines.iter().any(|s| {
        ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
            .iter()
            .any(|m| s.contains(m))
    })
}
