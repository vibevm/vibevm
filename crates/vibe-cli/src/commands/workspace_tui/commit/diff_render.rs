#![deny(unsafe_code)]
//! Diff projection and rendering use accepted in-memory data.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::system::{empty::EmptyState, panel::Panel};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint as C, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::paragraph::{Paragraph, Wrap};
impl CommitScreenState {
    pub(super) fn draw_diff(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        narrow: bool,
    ) {
        self.diff_width.set(area.width);
        let mut title = vec![Span::raw(lang.tr("Diff", "Различия"))];
        if let Some(diff) = &self.diff {
            title.push(Span::raw(format!(" · {}", clean_text(&diff.rel_path))));
        }
        if narrow {
            title.push(Span::raw(
                lang.tr(" · Tab: switch slot", " · Tab: сменить слот"),
            ));
        }
        let inner = Panel::paint(
            area,
            &Line::from(title).to_string(),
            self.focus == CommitFocus::Diff && self.overlay.is_none(),
            theme,
            buf,
        );
        let mm =
            !self.staging()
                && self.snapshot.as_ref().is_some_and(|s| {
                    s.repo.changes.entries.iter().any(|e| {
                        Some(&e.rel_path) == self.diff_path.as_ref() && e.staged_outside_vwt
                    })
                });
        let warning = lang.tr("Partially staged outside vwt. Unrelated staged edits are preserved; conflicting edits block the commit.", "Часть изменений проиндексирована вне vwt. Коммит сохранит другие правки в индексе и остановится при конфликте.");
        let warning_height = if mm {
            (Line::raw(warning).width() as u16 / inner.width.max(1) + 2).min(inner.height)
        } else {
            0
        };
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([C::Length(warning_height), C::Min(0)])
            .split(inner);
        if mm {
            Paragraph::new(warning)
                .wrap(Wrap { trim: false })
                .style(theme.warning())
                .render(areas[0], buf);
        }
        let mut area = areas[1];
        if !area.is_empty() {
            let label = crate::commands::tree::tui::ui::system::wrap::display(
                match self.diff_key.as_ref().map(|k| k.pair) {
                    Some(DiffPair::HeadIndex) => lang.tr("HEAD → index", "HEAD → индекс"),
                    Some(DiffPair::IndexDisk) => {
                        lang.tr("index → working files", "индекс → рабочие файлы")
                    }
                    _ => lang.tr("HEAD → working files", "HEAD → рабочие файлы"),
                },
                theme.tier(),
            );
            let mut label = label.to_string();
            if let Some(k) = &self.diff_key
                && let Some(id) = &k.list
                && k.edits.iter().any(|e| &e.owner != id)
                && let Some(list) = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.lists.lists.iter().find(|l| &l.id == id))
            {
                let lines = k
                    .edits
                    .iter()
                    .filter(|e| &e.owner == id)
                    .map(|e| format!("@{}", e.key.anchor.old_start0 + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                label = format!(
                    "{}: {lines} {} {label}",
                    clean_text(list.display_name(lang == UiLang::Ru)),
                    if theme.tier().uses_ascii_frames() {
                        "|"
                    } else {
                        "·"
                    }
                );
            }
            let slot = self
                .diff_key
                .as_ref()
                .and_then(|k| k.list.as_deref())
                .and_then(|id| self.list_slot(id));
            if let Some(n) = slot {
                label = format!("[{n}] {label}");
            }
            buf.set_stringn(area.x, area.y, label, area.width as usize, theme.dim());
            if let Some(n) = slot
                && theme.tier() != Tier::T0
            {
                buf.set_stringn(
                    area.x,
                    area.y,
                    format!("[{n}]"),
                    area.width as usize,
                    theme.changelist_style(n, false),
                );
            }
            area.y += 1;
            area.height -= 1;
        }
        if let Some(diff) = &self.diff {
            if diff.is_secret_masked {
                return EmptyState::paint(
                    area,
                    lang.tr("Secret masked", "Секрет скрыт"),
                    Some(lang.tr("r: reveal", "r: показать")),
                    theme,
                    buf,
                );
            }
            let mut view = diff.view.borrow_mut();
            view.draw(
                area,
                self.focus == CommitFocus::Diff && self.overlay.is_none(),
                lang,
                theme,
                buf,
            );
            if !self.staging() && !area.is_empty() {
                self.draw_owners(&view, area, buf, theme, lang);
            }
        } else if self.diff_path.is_some() {
            EmptyState::paint(area, lang.tr("Loading…", "Загрузка…"), None, theme, buf);
        }
    }
    // Keep the shared diff checkbox and cursor columns intact. Join visible
    // changes to verified HEAD ranges, including hunks outside the selected list.
    fn draw_owners(
        &self,
        view: &dv::DiffViewState,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        l: UiLang,
    ) {
        let (Some(key), Some(s), Some(doc)) = (&self.diff_key, &self.snapshot, view.document())
        else {
            return;
        };
        let offset = 4 + u16::from(
            theme.tier() == Tier::T0 && self.focus == CommitFocus::Diff && self.overlay.is_none(),
        );
        for (y, i) in (area.y..area.bottom()).zip(view.scroll..view.projection.rows.len()) {
            let dv::DiffRow::HunkHeader(h) = view.projection.rows[i] else {
                continue;
            };
            let c = &doc.changes[h];
            let start = c.start_old.saturating_sub(usize::from(c.old_count != 0)) as u64;
            let j = key
                .edits
                .partition_point(|e| e.key.anchor.old_start0 <= start)
                .saturating_sub(1);
            let edit = key.edits.get(j);
            let Some(id) = edit.map(|e| &e.owner).or(key.list.as_ref()) else {
                continue;
            };
            let Some(list) = s.lists.lists.iter().find(|list| &list.id == id) else {
                continue;
            };
            let Some(slot) = self.list_slot(id) else {
                continue;
            };
            let stage = match edit {
                Some(e) if e.staged => l.tr(" staged", " в индексе"),
                Some(e) if e.partially_staged => l.tr(" partially staged", " частично в индексе"),
                _ => "",
            };
            let x = area.x + if i == view.cursor { offset } else { 4 };
            let width = area.right().saturating_sub(x) as usize;
            if width == 0 {
                continue;
            }
            let name = clean_text(list.display_name(l == UiLang::Ru));
            let name = crate::commands::tree::tui::ui::system::wrap::truncate_tail(
                &name,
                width.saturating_sub(4 + Line::raw(stage).width()),
                theme.tier(),
            );
            let label = format!(
                "[{slot}] {name}{stage} @@ -{},{} +{},{} @@",
                c.start_old, c.old_count, c.start_new, c.new_count
            );
            let style = buf[(x, y)].style();
            buf.set_stringn(x, y, label, width, style);
        }
    }
}
#[cfg(test)]
mod polish_tests {
    use super::tests::render;
    use super::*;

    #[test]
    fn hook_modal_is_localized_and_preserves_multiline_output_without_wrapper() {
        let mut state = CommitScreenState::default();
        state.overlay = Some(Overlay::HookOutput { title: "pre-commit".into(),
            output: "invalid `commit`: commit hook failed:\nLINE1_FAIL\nLINE2_LINT_TOKEN; supply a valid value matching the documented contract...".into(), scroll: 0 });
        for (lang, title, close) in [
            (UiLang::En, "pre-commit hook failed", "[ Close ]"),
            (UiLang::Ru, "Хук pre-commit не пройден", "[ Закрыть ]"),
        ] {
            let area = Rect::new(0, 0, 160, 36);
            let mut buf = Buffer::empty(area);
            for cell in &mut buf.content {
                cell.set_symbol("Z");
            }
            state.draw(area, &mut buf, &Theme::default(), lang, "Ctrl+S");
            let layout = state.modal_layout.borrow();
            for pos in layout.as_ref().unwrap().body.positions() {
                assert_ne!(buf[pos].symbol(), "Z");
            }
            drop(layout);
            let text = render(&state, lang, 160, 36, "Ctrl+S");
            assert!(text.contains(title) && text.contains(close), "{text}");
            assert!(!text.contains("invalid `commit`") && !text.contains("documented contract"));
            assert!(
                text.lines()
                    .any(|l| l.contains("LINE1_FAIL") && !l.contains("LINE2_LINT_TOKEN"))
            );
            assert!(
                text.lines()
                    .any(|l| l.contains("LINE2_LINT_TOKEN") && !l.contains("LINE1_FAIL"))
            );
        }
    }
}
