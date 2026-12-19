#![deny(unsafe_code)]

use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Theme, Tier},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use unicode_width::UnicodeWidthStr;

pub(crate) struct SearchBarView<'a> {
    pub query: &'a str,
    pub replace: Option<&'a str>,
    pub focus_replace: bool,
    pub current: Option<usize>,
    pub total: usize,
}

pub(crate) fn render_search_bar(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    view: SearchBarView<'_>,
) {
    let area = area.intersection(buf.area);
    if area.is_empty() {
        return;
    }
    for x in area.x..area.right() {
        let cell = &mut buf[(x, area.y)];
        cell.reset();
        cell.set_style(theme.panel());
    }
    let (counter, style) = if view.total > 0 {
        let cur = match view.current {
            Some(n) => n.to_string(),
            None if theme.tier().uses_ascii_frames() => "-".to_owned(),
            None => "–".to_owned(),
        };
        (format!("[{cur}/{}]", view.total), theme.dim())
    } else if !view.query.is_empty() {
        (
            lang.tr("No matches", "Нет совпадений").to_owned(),
            theme.warning(),
        )
    } else {
        (String::new(), theme.dim())
    };
    let width = usize::from(area.width);
    let available = width.saturating_sub(counter.width());
    buf.set_stringn(
        area.x + available as u16,
        area.y,
        &counter,
        width - available,
        style,
    );
    let available = available.saturating_sub(usize::from(!counter.is_empty()));
    let split = if view.replace.is_some() {
        available / 2
    } else {
        available
    };
    let mut field = |offset: usize, size: usize, label: &str, value: &str, focused: bool| {
        if size == 0 {
            return;
        }
        let marker = if focused && theme.tier() == Tier::T0 {
            "> "
        } else {
            ""
        };
        let style = if focused {
            theme.cursor_active()
        } else {
            theme.text()
        };
        buf.set_stringn(
            area.x + offset as u16,
            area.y,
            format!("{marker}{label} {value}"),
            size,
            style,
        );
    };
    field(
        0,
        split,
        lang.tr("Find:", "Поиск:"),
        view.query,
        !view.focus_replace,
    );
    if let Some(value) = view.replace {
        field(
            split,
            available - split,
            lang.tr("Replace:", "Замена:"),
            value,
            view.focus_replace,
        );
    }
}
