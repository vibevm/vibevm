#![deny(unsafe_code)]
//! The copy-settings modal (PROP-037 §10.2 `#copy-flow`): two `RadioGroup`s —
//! **format** (Markdown / PNG) and **destination** (clipboard / file) — with
//! `↑`/`↓` moving the selection within the focused group, `Tab`/`Shift+Tab`
//! cycling focus between the two groups, `Enter` confirming, `Esc` cancelling.
//! Confirming with destination = file pushes the [`super::FileDest`] modal over
//! this one (the depth-2 cascade); selecting PNG routes to ComingSoon (§10.4).
//!
//! The modal owns two [`RadioGroup`]s directly — their navigation and render are
//! reused as-is (PROP-037 §2.7); this struct adds only the focus-between-groups
//! policy and the value accessors the confirm logic reads.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#copy-flow");

use super::super::{
    render::{dialog, hint},
    ui::system::modal::{Modal, ModalBlock, ModalKind},
};
use crate::commands::tg_i18n::UiLang;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::Rect;
use specmark::spec;

use super::super::theme::Theme;
use super::super::ui::RadioGroup;

/// The copy format (PROP-037 §10.2). Markdown is real today; PNG is reserved
/// (§10.4 — routes to the ComingSoon placeholder).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFormat {
    /// Serialize the screen as Markdown (§10.3).
    Markdown,
    /// Rasterize to PNG — reserved; routes to ComingSoon (§10.4).
    Png,
}

/// The copy destination (PROP-037 §10.2/§10.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyDest {
    /// Write to the system clipboard (the default).
    Clipboard,
    /// Write to a file — pushes the file-path modal (§10.5).
    File,
}

/// The open copy-settings modal (PROP-037 §10.2). Owns the two radio groups and
/// which one currently holds the `↑`/`↓` focus.
#[derive(Debug, Clone)]
pub struct CopySettings {
    /// 0 = format group focused, 1 = destination group focused.
    focus: usize,
    format: RadioGroup,
    dest: RadioGroup,
}

impl CopySettings {
    /// Build the modal with both groups at their first option (Markdown /
    /// clipboard — the defaults and the common case).
    #[must_use]
    pub fn new() -> Self {
        Self {
            focus: 0,
            format: RadioGroup::new("Format", vec!["Markdown".into(), "PNG".into()]),
            dest: RadioGroup::new("Destination", vec!["Clipboard".into(), "File".into()]),
        }
    }

    /// The selected format.
    #[must_use]
    pub fn format_value(&self) -> CopyFormat {
        if self.format.selected_index() == 1 {
            CopyFormat::Png
        } else {
            CopyFormat::Markdown
        }
    }

    /// The selected destination.
    #[must_use]
    pub fn dest_value(&self) -> CopyDest {
        if self.dest.selected_index() == 1 {
            CopyDest::File
        } else {
            CopyDest::Clipboard
        }
    }

    /// Move the selection up within the focused group.
    pub fn select_up(&mut self) {
        self.focused_group_mut().select_up();
    }

    /// Move the selection down within the focused group.
    pub fn select_down(&mut self) {
        self.focused_group_mut().select_down();
    }

    /// Cycle focus to the next group (Tab).
    pub fn focus_next(&mut self) {
        self.focus = (self.focus + 1) % 2;
    }

    /// Cycle focus to the previous group (Shift+Tab).
    pub fn focus_prev(&mut self) {
        self.focus = (self.focus + 1) % 2;
    }

    /// The focused group (0 = format, 1 = destination).
    #[cfg(test)]
    #[must_use]
    pub fn focused_group(&self) -> usize {
        self.focus
    }

    /// Borrow the focused radio group mutably for navigation.
    fn focused_group_mut(&mut self) -> &mut RadioGroup {
        match self.focus {
            0 => &mut self.format,
            _ => &mut self.dest,
        }
    }

    /// Render the modal centred over `area` (PROP-037 §10.2): a titled
    /// [`Window`] with the two radio groups stacked, the focused group marked
    /// with the theme `▸` focus arrow, and a key hint on the last row.
    #[spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#copy-flow")]
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let mut blocks = Vec::new();
        for (i, (name, labels, selected)) in [
            (
                l.tr("Format", "Формат"),
                ["Markdown", "PNG"],
                self.format.selected_index(),
            ),
            (
                l.tr("Destination", "Назначение"),
                [l.tr("Clipboard", "Буфер обмена"), l.tr("File", "Файл")],
                self.dest.selected_index(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            blocks.push(if i == self.focus {
                ModalBlock::Heading(name)
            } else {
                ModalBlock::Note(name)
            });
            blocks.push(ModalBlock::RadioRow {
                options: labels
                    .iter()
                    .enumerate()
                    .map(|(n, &label)| (label, n == selected))
                    .collect(),
                caption: None,
            });
        }
        let spec = dialog(
            ModalKind::Form,
            l.tr("Copy", "Копирование"),
            blocks,
            vec![
                hint("Enter", l.tr("Apply", "Применить"), 0),
                hint("Esc", l.tr("Cancel", "Отмена"), 1),
                hint("Tab", l.tr("Group", "Группа"), 2),
                hint("Up/Down", l.tr("Select", "Выбрать"), 3),
            ],
        );
        Modal::paint(area, &spec, theme, buf);
    }
}
impl Default for CopySettings {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::layout::Position;

    #[test]
    fn defaults_are_markdown_and_clipboard_with_format_focused() {
        let cs = CopySettings::new();
        assert_eq!(cs.format_value(), CopyFormat::Markdown);
        assert_eq!(cs.dest_value(), CopyDest::Clipboard);
        assert_eq!(cs.focused_group(), 0, "format group focused by default");
    }

    #[test]
    fn navigation_moves_the_selection_within_the_focused_group() {
        let mut cs = CopySettings::new();
        // Format group focused: select_down → PNG.
        cs.select_down();
        assert_eq!(cs.format_value(), CopyFormat::Png);
        assert_eq!(cs.dest_value(), CopyDest::Clipboard, "dest untouched");
        cs.select_up();
        assert_eq!(cs.format_value(), CopyFormat::Markdown);
    }

    #[test]
    fn tab_cycles_focus_between_the_two_groups() {
        let mut cs = CopySettings::new();
        assert_eq!(cs.focused_group(), 0);
        cs.focus_next();
        assert_eq!(cs.focused_group(), 1, "Tab → destination group");
        // Now ↑/↓ moves the destination selection.
        cs.select_down();
        assert_eq!(cs.dest_value(), CopyDest::File);
        assert_eq!(cs.format_value(), CopyFormat::Markdown, "format untouched");
        cs.focus_next();
        assert_eq!(cs.focused_group(), 0, "Tab wraps back to format");
    }

    #[test]
    fn render_paints_both_radio_group_labels() {
        let theme = Theme::default();
        let cs = CopySettings::new();
        let area = Rect::new(0, 0, 40, 14);
        let mut buf = Buffer::empty(area);
        cs.render(area, &mut buf, &theme, UiLang::En);
        // Both labels appear somewhere in the rendered buffer.
        let has_format = (0..area.width)
            .any(|x| (0..area.height).any(|y| buf[Position::new(x, y)].symbol() == "F"));
        let has_dest = (0..area.width)
            .any(|x| (0..area.height).any(|y| buf[Position::new(x, y)].symbol() == "D"));
        assert!(has_format, "the Format group label is rendered");
        assert!(has_dest, "the Destination group label is rendered");
    }
}
