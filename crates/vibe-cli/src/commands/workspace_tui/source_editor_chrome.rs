#![deny(unsafe_code)]

use super::{Buffer, MENU, Path, Rect, SourceEditor, SourceOverlay, Theme, UiLang};
use crate::commands::tree::tui::{
    theme::Tier,
    ui::{KeyBar, KeyCap, active_selection, window::Window},
};
use ratatui_core::style::{Color, Style};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

fn truncate_left(title: &str, width: usize, tier: Tier) -> String {
    if title.width() <= width {
        return title.to_owned();
    }
    let marker = if tier == Tier::T0 { "..." } else { "…" };
    let mut remaining = width.saturating_sub(marker.width());
    let mut start = title.len();
    for (index, g) in title.grapheme_indices(true).rev() {
        let Some(rest) = remaining.checked_sub(g.width()) else {
            break;
        };
        remaining = rest;
        start = index;
    }
    format!("{marker}{}", &title[start..])
}

fn row(buf: &mut Buffer, area: Rect, y: u16, text: &str, style: Style) {
    for x in area.x..area.right() {
        buf[(x, y)].reset();
        buf[(x, y)].set_style(style);
    }
    buf.set_stringn(area.x, y, text, usize::from(area.width), style);
}

impl SourceEditor {
    pub(super) fn draw_chrome(&self, area: Rect, buf: &mut Buffer, theme: &Theme) -> Rect {
        let dirty = if self.is_dirty() { "* " } else { "" };
        let plain = if self.plain_only {
            "[PLAIN >10 MiB] "
        } else {
            ""
        };
        let width = usize::from(area.width).saturating_sub(dirty.width() + plain.width());
        let title = truncate_left(&self.title, width, theme.tier());
        row(
            buf,
            area,
            area.y,
            &format!("{dirty}{plain}{title}"),
            theme.panel(),
        );
        let mut body = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
        if body.height > 0 {
            body.height -= 1;
            let labels = if matches!(self.lang, UiLang::En) {
                ["Save", "Find", "Menu", "Close"]
            } else {
                ["Сохранить", "Поиск", "Меню", "Закрыть"]
            };
            let items = std::array::from_fn::<_, 4, _>(|i| KeyCap {
                num: ["2", "7", "9", "10"][i],
                label: labels[i],
                target: None,
                enabled: true,
            });
            KeyBar { items: &items }.render(
                Rect::new(area.x, body.bottom(), area.width, 1),
                buf,
                theme,
                None,
            );
        }
        if body.height > 0 {
            body.height -= 1;
            let doc = self.document();
            let pos = self.position();
            let ext = Path::new(&self.title)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("text");
            let eol = doc.eol().label();
            let sep = if theme.tier() == Tier::T0 { "|" } else { "·" };
            let status = format!(
                "{ext} {sep} {} {sep} {eol} {sep} {} lines {sep} Ln {}, Col {}",
                doc.encoding().encoding.name(),
                doc.len_lines(),
                pos.line + 1,
                pos.col + 1
            );
            let status = truncate_left(&status, area.width.into(), theme.tier());
            row(buf, area, body.bottom(), &status, theme.panel());
        }
        let bar = match &self.overlay {
            Some(SourceOverlay::Find {
                query,
                replace,
                focus_replace,
            }) => {
                let marker = if *focus_replace { "" } else { ">" };
                let suffix = replace
                    .as_ref()
                    .map(|r| {
                        format!(
                            "  {}Replace: {r}  Alt+A: All",
                            if *focus_replace { ">" } else { "" }
                        )
                    })
                    .unwrap_or_default();
                Some(format!("{marker}Find: {query}{suffix}"))
            }
            Some(SourceOverlay::Goto { input }) => Some(format!("Go to line: {input}")),
            _ => None,
        };
        if let Some(bar) = bar
            && body.height > 0
        {
            body.height -= 1;
            row(buf, area, body.bottom(), &bar, theme.panel());
        }
        body
    }

    pub(super) fn draw_menu(&self, area: Rect, buf: &mut Buffer, theme: &Theme, selected: usize) {
        let title = if matches!(self.lang, UiLang::En) {
            " Editor "
        } else {
            " Редактор "
        };
        let inner = Window::centered(area, buf, title, 32, MENU.len() as u16 + 2, theme);
        for (i, (label, _, _)) in MENU.iter().take(usize::from(inner.height)).enumerate() {
            let marker = if selected == i && theme.tier() == Tier::T0 {
                ">"
            } else {
                " "
            };
            let mut style = theme.modal_surface();
            if selected == i {
                style = style.patch(active_selection(theme));
            }
            row(
                buf,
                inner,
                inner.y + i as u16,
                &format!("{marker} {label}"),
                style,
            );
        }
    }
}

// Margin providers and wide-glyph continuation cells can reset the widget fill.
pub(super) fn fill_gaps(area: Rect, buf: &mut Buffer, theme: &Theme) {
    if let Some(bg) = theme.surface().bg {
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let cell = &mut buf[(x, y)];
                if cell.bg == Color::Reset {
                    cell.set_bg(bg);
                }
            }
        }
    }
}
