#![deny(unsafe_code)]
pub(super) use crate::commands::tree::tui::ui::system::{
    empty::EmptyState,
    form::{Form as FieldGroup, FormField},
    hint_bar::{HintBar, HintEntry},
    modal::*,
    panel::Panel,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Theme, Tier},
        ui::{
            hit_map::{HitMap, HitTarget},
            system::{
                cursor::{CursorState, paint_row_bg},
                table::*,
                wrap,
            },
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

pub(super) fn spec(kind: ModalKind, title: &str, max_width: u16) -> ModalSpec<'_> {
    ModalSpec {
        kind,
        title,
        blocks: vec![],
        buttons: vec![],
        focused_button: usize::MAX,
        max_width,
        max_height: u16::MAX,
        hint_entries: vec![],
    }
}
pub(super) fn button(label: &str) -> ModalButton<'_> {
    ModalButton {
        label,
        enabled: true,
        destructive: false,
    }
}
pub(super) fn hint<'a>(key: &'a str, label: &'a str) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority: 0,
        is_help: false,
    }
}

// A rich editor or image needs a rectangular canvas, not wrapped text. Reserve
// its measured columns and rows in M1 so air, buttons and scrim stay shared.
pub(super) fn canvas(width_sample: &str, height: usize) -> ModalBlock<'_> {
    ModalBlock::ListRows(
        (0..height)
            .map(|i| ListRow {
                label: if i == 0 { width_sample } else { "" },
                active: false,
            })
            .collect(),
    )
}
pub(super) fn clear(area: Rect, buf: &mut Buffer, style: Style) {
    for p in area.intersection(buf.area).positions() {
        buf[p].reset();
        buf[p].set_style(style);
    }
}
pub(super) fn scope(value: &str, lang: UiLang) -> String {
    match value {
        "local" => lang.tr("local", "локальный").into(),
        "global" => lang.tr("global", "глобальный").into(),
        "project" => lang.tr("project", "проектный").into(),
        "user" => lang.tr("user", "пользовательский").into(),
        _ => super::safe(value),
    }
}
pub(super) fn packages(n: usize, lang: UiLang) -> String {
    let ru = match (n % 100, n % 10) {
        (11..=14, _) => "пакетов",
        (_, 1) => "пакет",
        (_, 2..=4) => "пакета",
        _ => "пакетов",
    };
    format!(
        "{n} {}",
        lang.tr(if n == 1 { "package" } else { "packages" }, ru)
    )
}
#[test]
fn russian_package_counts() {
    for (n, expected) in [
        (1, "1 пакет"),
        (2, "2 пакета"),
        (5, "5 пакетов"),
        (11, "11 пакетов"),
        (21, "21 пакет"),
        (112, "112 пакетов"),
    ] {
        assert_eq!(packages(n, UiLang::Ru), expected);
    }
}

pub(super) fn col(
    id: &'static str,
    title: &str,
    min: u16,
    weight: u16,
    drop_rank: Option<u8>,
) -> TableCol {
    TableCol {
        id,
        title: title.into(),
        min,
        weight,
        align: if id == "version" {
            TableAlign::Right
        } else {
            TableAlign::Left
        },
        truncate: TruncateMode::Tail,
        drop_rank,
    }
}
pub(super) struct Grid<'a> {
    pub pane: u8,
    pub focused: bool,
    pub selected: usize,
    pub columns: &'a [TableCol],
}
impl Grid<'_> {
    pub fn paint(
        &self,
        area: Rect,
        rows: impl Iterator<Item = Vec<(String, Style)>>,
        theme: &Theme,
        buf: &mut Buffer,
        hits: &mut HitMap,
    ) -> Rect {
        if area.is_empty() {
            return area;
        }
        let body = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };
        let gutter = u16::from(theme.tier() == Tier::T0);
        let content = Rect::new(area.x + gutter, area.y, area.width - gutter, 1);
        let geom = TableGeometry::plan(content.width, self.columns);
        paint_table_header(content, &geom, self.columns, theme, buf);
        if self.pane == 1 {
            for span in &geom.columns {
                if let Some(key) = ['n', 'v', 'k'].get(span.index) {
                    hits.push(
                        Rect::new(content.x + span.x, content.y, span.width, 1),
                        HitTarget::Key(KeyCode::Char(*key), KeyModifiers::ALT),
                    );
                }
            }
        }
        let offset = (self.selected + 1).saturating_sub(body.height.into());
        for (y, (index, cells)) in (body.y..body.bottom()).zip(rows.enumerate().skip(offset)) {
            let row = Rect {
                y,
                height: 1,
                ..body
            };
            let cursor = if index != self.selected {
                CursorState::None
            } else if self.focused {
                CursorState::Active
            } else {
                CursorState::Inactive
            };
            paint_row_bg(row, cursor, theme, buf);
            let values: Vec<_> = cells.iter().map(|(s, _)| s.as_str()).collect();
            paint_table_row(
                Rect { y, ..content },
                &geom,
                self.columns,
                &values,
                theme,
                buf,
            );
            if cursor == CursorState::None {
                for span in &geom.columns {
                    buf.set_style(
                        Rect::new(content.x + span.x, y, span.width, 1),
                        cells[span.index].1,
                    );
                }
            }
            hits.push(
                row,
                HitTarget::Row {
                    pane: self.pane,
                    index,
                },
            );
        }
        body
    }
}

// Shared embedded editors, image previews and legacy status widgets can also
// supply decorations. Keep their single-cell fallback within the painted rect.
pub(super) fn plain(area: Rect, buf: &mut Buffer, theme: &Theme) {
    if theme.tier() != Tier::T0 {
        return;
    }
    for p in area.intersection(buf.area).positions() {
        let cell = &mut buf[p];
        let sym = cell.symbol();
        if sym.is_ascii() {
            continue;
        }
        let fallback = match sym {
            "▲" | "↑" => "^",
            "▼" | "↓" => "v",
            "○" => "o",
            "★" | "◆" | "◉" => "*",
            "◀" | "←" => "<",
            "▶" | "→" | "↩" => ">",
            "≤" => "<",
            "…" => ".",
            "▀" | "▄" | "█" => "#",
            _ => {
                let text = wrap::display(sym, Tier::T0);
                if text != sym {
                    let text = text.into_owned();
                    cell.set_symbol(&text);
                }
                continue;
            }
        };
        cell.set_symbol(fallback);
    }
}
