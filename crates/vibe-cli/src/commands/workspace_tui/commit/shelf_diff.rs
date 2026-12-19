#![deny(unsafe_code)]
//! Read-only per-file views built when a shelf or stash reply is accepted.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::system::{
    empty::EmptyState,
    panel::Panel,
    wrap::{display, truncate_tail},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::{
    cell::{Cell, RefCell},
    path::Path,
};
use vibe_wt::shelf::ShelfPreviewFile;

pub(super) struct Preview {
    pub(super) title: String,
    stash: bool,
    files: Vec<FileView>,
    index: usize,
    viewport: Cell<Rect>,
}
struct FileView {
    file: ShelfPreviewFile,
    view: RefCell<dv::DiffViewState>,
}
impl FileView {
    fn new(mut file: ShelfPreviewFile, prefs: dv::DiffPrefs) -> Self {
        let source = match file.diff_text.as_str() {
            "[binary]" => dv::DiffLimitState::Binary,
            "[protected]" | "[diff too large]" => dv::DiffLimitState::Empty(String::new()),
            patch => dv::DiffDocument::from_patch(patch, false),
        };
        // Only a soft-capped file can need the original patch again.
        if !matches!(
            source,
            dv::DiffLimitState::TooLarge {
                hard_capped: false,
                ..
            } | dv::DiffLimitState::Empty(_)
        ) {
            file.diff_text = String::new();
        }
        let view = dv::DiffViewState::new(source, prefs, Some(Path::new(&file.rel_path)));
        Self {
            file,
            view: RefCell::new(view),
        }
    }
}
impl Preview {
    pub(super) fn new(
        title: String,
        files: Vec<ShelfPreviewFile>,
        stash: bool,
        prefs: dv::DiffPrefs,
    ) -> Self {
        Self {
            title,
            stash,
            files: files.into_iter().map(|f| FileView::new(f, prefs)).collect(),
            index: 0,
            viewport: Cell::default(),
        }
    }
    pub(super) fn view_mut(&mut self) -> Option<&mut dv::DiffViewState> {
        Some(self.files.get_mut(self.index)?.view.get_mut())
    }
    pub(super) fn step(&mut self, next: bool) {
        let index = self.index.saturating_add_signed(if next { 1 } else { -1 });
        if index != self.index && index < self.files.len() {
            let prefs = self.files[self.index].view.get_mut().prefs;
            self.index = index;
            let view = self.files[index].view.get_mut();
            view.prefs.view_mode = prefs.view_mode;
            view.prefs.word_diff = prefs.word_diff;
            view.adjust_context(prefs.context_lines as isize - view.prefs.context_lines as isize);
            view.set_viewport(self.viewport.get());
        }
    }
    pub(super) fn show_anyway(&mut self) {
        let Some(f) = self.files.get_mut(self.index) else {
            return;
        };
        let v = f.view.get_mut();
        if matches!(
            v.source(),
            dv::DiffLimitState::TooLarge {
                hard_capped: false,
                ..
            }
        ) {
            let source = dv::DiffDocument::from_patch(&std::mem::take(&mut f.file.diff_text), true);
            *v = dv::DiffViewState::new(source, v.prefs, Some(Path::new(&f.file.rel_path)));
            v.set_viewport(self.viewport.get());
        }
    }
    pub(super) fn mouse(&mut self, m: MouseEvent) {
        if !self.viewport.get().contains((m.column, m.row).into()) {
            return;
        }
        let Some(v) = self.view_mut() else { return };
        match m.kind {
            MouseEventKind::ScrollUp => v.wheel(-3),
            MouseEventKind::ScrollDown => v.wheel(3),
            MouseEventKind::Down(MouseButton::Left) => {
                if matches!(v.click(m.column, m.row), Some(dv::DiffHit::ShowAnyway)) {
                    self.show_anyway();
                }
            }
            _ => {}
        }
    }
}
impl CommitScreenState {
    pub(crate) fn external_sides(
        &self,
    ) -> Option<[super::super::foreground::external_diff::ExternalDiffSide; 2]> {
        use super::super::foreground::external_diff::ExternalDiffSide::*;
        if self.busy || self.captures() || self.focus != CommitFocus::Diff {
            return None;
        }
        if let Some(p) = &self.preview {
            // A shelf preview contains patch excerpts, not a writable checkout.
            let f = p.files.get(p.index)?;
            let view = f.view.borrow();
            let doc = view.document()?;
            return Some([&doc.old, &doc.new].map(|lines| {
                TempBytes {
                    suggested_name: f.file.rel_path.clone(),
                    bytes: lines
                        .iter()
                        .flat_map(|line| line.text.bytes().chain([b'\n']))
                        .collect(),
                }
            }));
        }
        let d = self.diff.as_ref()?;
        d.view.borrow().document()?;
        let entry = self
            .snapshot
            .as_ref()?
            .repo
            .changes
            .entries
            .iter()
            .find(|e| e.rel_path == d.rel_path)?;
        let temp = |bytes| TempBytes {
            suggested_name: d.rel_path.clone(),
            bytes,
        };
        let right = if entry.staged && !entry.unstaged {
            temp(d.bytes.1.clone())
        } else {
            WorktreeFile(self.root.as_ref()?.join(&d.rel_path))
        };
        Some([temp(d.bytes.0.clone()), right])
    }
    pub(crate) fn reload_diff(&mut self) {
        if let Some(path) = self.diff_path.clone() {
            self.diff = None;
            self.load_diff(path);
        }
    }
    pub(super) fn preview_focused(&self) -> bool {
        self.preview.is_some() && self.focus == CommitFocus::Diff && self.overlay.is_none()
    }
    pub(super) fn preview_hint(&self, l: UiLang, theme: &Theme) -> String {
        let zoom = if self.zoom {
            l.tr("normal view", "обычный вид")
        } else {
            l.tr("full screen", "во весь экран")
        };
        let files = if theme.tier() == Tier::T0 {
            "Alt+Up/Down"
        } else {
            "Alt+↑/↓"
        };
        format!(
            "{}: {zoom} · {}: {} · {files}: {} · w: {} · Esc: {}",
            self.keys.label("vibe.commit.diff", "zoom", "f"),
            self.keys.label("vibe.diff", "mode.toggle", "v"),
            l.tr("view", "вид"),
            l.tr("file", "файл"),
            l.tr("words", "слова"),
            l.tr("back", "назад")
        )
    }
    pub(super) fn draw_preview_or_diff(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        narrow: bool,
    ) {
        let Some(p) = &self.preview else {
            return self.draw_diff(area, buf, theme, lang, narrow);
        };
        self.diff_width.set(area.width);
        let kind = if p.stash {
            lang.tr("Stash", "Стэш")
        } else {
            lang.tr("Shelf", "Полка")
        };
        let title = format!("{kind} · {}", clean_text(&p.title));
        let focused = self.preview_focused();
        let mut inner = Panel::paint(area, &display(&title, theme.tier()), focused, theme, buf);
        let Some(f) = p.files.get(p.index) else {
            let empty = if p.stash {
                lang.tr("Empty stash", "Стэш пуст")
            } else {
                lang.tr("Empty shelf", "Полка пуста")
            };
            return EmptyState::paint(inner, empty, None, theme, buf);
        };
        let label = match f.file.layer.as_str() {
            "stash" => lang.tr("Stash base → stash", "База стэша → стэш"),
            // Working entries are compared to the shelf base commit, not the index.
            "working" => lang.tr("HEAD → shelf", "HEAD → полка"),
            "staged" => lang.tr("HEAD → shelf (staged)", "HEAD → полка (индекс)"),
            "untracked" => lang.tr("New file → shelf", "Новый файл → полка"),
            _ => lang.tr("shelved", "отложено"),
        };
        let mut header = clean_text(&f.file.rel_path);
        if p.files.len() > 1 {
            header.push_str(&format!(" ({}/{})", p.index + 1, p.files.len()));
        }
        header.push_str(&format!(" · {label}"));
        if let Some(summary) = &f.file.hunk_summary {
            header.push(' ');
            header.push_str(&clean_text(summary));
        }
        if !inner.is_empty() {
            let text = truncate_tail(
                &display(&header, theme.tier()),
                inner.width as usize,
                theme.tier(),
            );
            buf.set_stringn(inner.x, inner.y, text, inner.width as usize, theme.text());
            inner.y += 1;
            inner.height -= 1;
        }
        p.viewport.set(inner);
        let mut view = f.view.borrow_mut();
        if matches!(view.source(), dv::DiffLimitState::Empty(_)) {
            let msg = if f.file.diff_text == "[protected]" {
                lang.tr("Secret masked", "Секрет скрыт")
            } else {
                lang.tr("Diff too large", "Слишком большой файл")
            };
            return EmptyState::paint(inner, msg, None, theme, buf);
        }
        view.draw(inner, focused, lang, theme, buf);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{key, render};
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyModifiers as M};

    const PATCH: &str = "--- a/src/token.rs\n+++ b/src/token.rs\n@@ -12,2 +20,2 @@\n-let old = 1;\n+let new = 1;\n context\n";
    fn file(patch: &str) -> ShelfPreviewFile {
        ShelfPreviewFile {
            rel_path: "src/token.rs".into(),
            layer: "working".into(),
            diff_text: patch.into(),
            hunk_summary: Some("1 of 2 hunks".into()),
        }
    }
    fn state(patch: &str) -> CommitScreenState {
        let mut s = CommitScreenState::default();
        s.focus = CommitFocus::Diff;
        s.diff_prefs.view_mode = dv::DiffViewMode::Unified;
        s.preview = Some(Preview::new(
            "Test".into(),
            vec![file(patch), file(PATCH)],
            false,
            s.diff_prefs,
        ));
        s
    }
    fn view(s: &mut CommitScreenState) -> &mut dv::DiffViewState {
        s.preview.as_mut().unwrap().view_mut().unwrap()
    }
    fn mouse(s: &mut CommitScreenState, kind: MouseEventKind, offset: u16) {
        let r = s.preview.as_ref().unwrap().viewport.get();
        s.handle(
            &Event::Mouse(MouseEvent {
                kind,
                column: r.x,
                row: r.y + offset,
                modifiers: M::NONE,
            }),
            false,
            UiLang::En,
        );
    }
    pub(in crate::commands::workspace_tui::commit) fn check_unified_preview(
        s: &mut CommitScreenState,
    ) {
        let preview = s.preview.take();
        let shelf_id = s.rows()[s.cursor].key.clone();
        s.accept_shelf_reply(Reply::ShelfPreview {
            shelf_id,
            files: vec![file(PATCH)],
        });
        view(s).prefs.view_mode = dv::DiffViewMode::Unified;
        let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
        assert!(
            text.contains("src/token.rs · HEAD → shelf 1 of 2 hunks"),
            "{text}"
        );
        for (number, word) in [
            ("12", "old"),
            ("20", "new"),
            ("13", "context"),
            ("21", "context"),
        ] {
            assert!(
                text.lines().any(|r| r.contains(number) && r.contains(word)),
                "{text}"
            );
        }
        assert!(!text.contains("--- a/") && !text.contains("+++ b/"));
        s.preview = preview;
    }
    #[test]
    fn file_hunk_fold_mouse_and_zoom() {
        let mut s = state(&format!(
            "@@ -1,42 +1,42 @@\n-a\n+b\n{}-c\n+d\n",
            " context\n".repeat(40)
        ));
        let text = render(&s, UiLang::Ru, 120, 36, "Ctrl+S");
        assert!(
            text.contains("f: во весь экран") && text.contains("v: вид"),
            "{text}"
        );
        key(&mut s, K::Char('v'), M::NONE);
        assert!(s.narrow_notice.as_deref().unwrap().contains("f —"));
        key(&mut s, K::Char('f'), M::NONE);
        render(&s, UiLang::En, 120, 36, "Ctrl+S");
        key(&mut s, K::Char('v'), M::NONE);
        assert!(view(&mut s).layout.split());
        key(&mut s, K::Char('f'), M::NONE);
        assert!(!s.zoom);
        render(&s, UiLang::En, 120, 36, "Ctrl+S");
        let rows = &view(&mut s).projection.rows;
        let n = rows.len();
        let fold = rows
            .iter()
            .position(|r| matches!(r, dv::DiffRow::Fold { .. }))
            .unwrap();
        mouse(&mut s, MouseEventKind::Down(MouseButton::Left), fold as u16);
        assert!(view(&mut s).projection.rows.len() > n);
        mouse(&mut s, MouseEventKind::ScrollDown, 0);
        assert!(view(&mut s).scroll > 0);
        key(&mut s, K::Char('Z'), M::SHIFT);
        assert_eq!(view(&mut s).projection.rows.len(), n);
        key(&mut s, K::Home, M::NONE);
        key(&mut s, K::F(7), M::NONE);
        assert_eq!(view(&mut s).current_right_line(), Some(42));
        for (code, mods, index) in [
            (K::Char(']'), M::NONE, 1),
            (K::Char('['), M::NONE, 0),
            (K::Down, M::ALT, 1),
            (K::Up, M::ALT, 0),
            (K::Char('J'), M::SHIFT, 1),
            (K::Char('K'), M::SHIFT, 0),
        ] {
            key(&mut s, code, mods);
            assert_eq!(s.preview.as_ref().unwrap().index, index);
        }
        for (code, mods) in [
            (K::Char('u'), M::NONE),
            (K::Char('U'), M::SHIFT),
            (K::F(8), M::NONE),
        ] {
            key(&mut s, code, mods);
            assert!(s.overlay.is_none() && s.notice.is_none());
        }
    }
    #[test]
    fn preview_limits_and_special_files() {
        for click in [false, true] {
            let mut s = state(&format!(
                "{PATCH}{}",
                "x".repeat(dv::DEFAULT_DIFF_MAX_BYTES)
            ));
            let text = render(&s, UiLang::En, 120, 36, "Ctrl+S");
            assert!(text.contains("Show anyway"), "{text}");
            if click {
                mouse(&mut s, MouseEventKind::Down(MouseButton::Left), 0);
            } else {
                key(&mut s, K::Enter, M::NONE);
            }
            assert_eq!(view(&mut s).document().unwrap().changes.len(), 1);
        }
        let mut s = state(&"x".repeat(dv::HARD_DIFF_MAX_BYTES + 1));
        key(&mut s, K::Enter, M::NONE);
        assert!(matches!(
            view(&mut s).source(),
            dv::DiffLimitState::TooLarge {
                hard_capped: true,
                ..
            }
        ));
        for (patch, expected) in [
            ("[binary]", "Binary file"),
            ("[protected]", "Secret masked"),
            ("", "No differences"),
        ] {
            assert!(render(&state(patch), UiLang::En, 120, 36, "Ctrl+S").contains(expected));
        }
    }
    #[test]
    fn rust_syntax_roles_and_monochrome_words() {
        let mut s = state(PATCH);
        let area = Rect::new(0, 0, 120, 20);
        for tier in [Tier::T3, Tier::T0] {
            let theme = Theme::new(PaletteName::MisanthropicDark, tier);
            let mut buf = Buffer::empty(area);
            s.draw_preview_or_diff(area, &mut buf, &theme, UiLang::En, false);
            let r = s.preview.as_ref().unwrap().viewport.get();
            for (offset, sign, fg, word) in [
                (1, "-", theme.diff_removed_sign().fg, "[-old-]"),
                (2, "+", theme.diff_added_sign().fg, "{+new+}"),
            ] {
                let y = r.y + offset;
                let line = (r.x..r.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>();
                if tier == Tier::T0 {
                    assert!(line.contains(word), "{line}");
                } else {
                    let x = r.x + line.find(sign).unwrap() as u16;
                    assert_eq!(Some(buf[(x, y)].fg), fg);
                    let x = r.x + line.find("let").unwrap() as u16;
                    assert_ne!(buf[(x, y)].fg, buf[(x + 3, y)].fg);
                }
            }
        }
        key(&mut s, K::Char('w'), M::NONE);
        assert!(!view(&mut s).prefs.word_diff);
    }
}
