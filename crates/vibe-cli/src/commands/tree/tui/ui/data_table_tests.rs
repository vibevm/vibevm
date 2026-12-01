use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};

fn text(buf: &Buffer, area: Rect) -> String {
    (area.x..area.right())
        .map(|x| buf[(x, area.y)].symbol())
        .collect()
}

#[test]
fn exact_unicode_width_and_rich_styles_do_not_shift_neighbours() {
    let theme = Theme::default();
    let area = Rect::new(3, 2, 20, 5);
    let mut buf = Buffer::empty(Rect::new(0, 0, 28, 9));
    let columns = vec![
        Column::new("Пакет", Width::Fixed(8)),
        Column::new("Версия", Width::Fill(1)).right(),
    ];
    let rows = vec![vec![
        Line::from(vec![
            Span::styled("界e\u{301}", theme.warning()),
            Span::styled("пакетище", theme.accent()),
        ]),
        Line::raw("1.2"),
    ]];
    let geometry = DataTable::new(columns, rows).render(area, &mut buf, &theme);
    assert_eq!(geometry.rows, vec![(Rect::new(3, 4, 20, 1), 0)]);
    assert_eq!(buf[(3, 4)].symbol(), "界");
    assert_eq!(buf[(5, 4)].symbol(), "e\u{301}");
    assert_eq!(buf[(10, 4)].symbol(), "…");
    assert_eq!(buf[(20, 4)].symbol(), "1");
    assert_eq!(buf[(22, 4)].symbol(), "2");
    assert_eq!(buf[(3, 4)].fg, theme.warning().fg.unwrap());
    assert_eq!(buf[(2, 4)].symbol(), " ");
    assert_eq!(buf[(23, 4)].symbol(), " ");
}

#[test]
fn headers_and_rows_report_original_indices_after_hiding_and_scrolling() {
    let theme = Theme::default();
    let mut buf = Buffer::empty(Rect::new(0, 0, 30, 6));
    let columns = vec![
        Column::new("Hidden", Width::Fixed(8))
            .visible_at(40)
            .sortable(None),
        Column::new("Name", Width::Fill(1)).sortable(Some(false)),
        Column::new("Kind", Width::Fixed(5)).sortable(None),
    ];
    let rows = (0..20)
        .map(|i| {
            vec![
                Line::raw("hidden"),
                Line::raw(format!("row{i}")),
                Line::raw("spot"),
            ]
        })
        .collect();
    let geometry = DataTable::new(columns, rows)
        .selected(8)
        .render(buf.area, &mut buf, &theme);
    assert_eq!(geometry.offset, 5);
    assert_eq!(geometry.rows[0].1, 5);
    assert_eq!(geometry.rows[3].1, 8);
    assert_eq!(
        geometry.headers.iter().map(|(_, i)| *i).collect::<Vec<_>>(),
        vec![1, 2]
    );
    // 4 visible of 20 rows => one-cell thumb; offset 5 rounds to the top slot.
    assert_eq!(buf[(29, 2)].symbol(), "┃");
    assert_eq!(buf[(29, 3)].symbol(), "│");
    assert!(text(&buf, Rect::new(0, 0, 29, 1)).contains("Name ▼"));
    assert_eq!(buf[(28, 5)].bg, theme.row_selection().bg.unwrap());
}

#[test]
fn narrow_and_empty_rectangles_never_write_outside_the_table() {
    let theme = Theme::default();
    for width in 0..12 {
        for height in 0..6 {
            let mut buf = Buffer::empty(Rect::new(0, 0, 20, 10));
            buf.set_string(0, 0, "sentinel", theme.text());
            let table = DataTable::new(
                vec![
                    Column::new("Package", Width::Min(12)),
                    Column::new("Version", Width::Fixed(10)),
                    Column::new("Kind", Width::Fill(2)),
                ],
                vec![vec![
                    Line::raw("界界界界界界界"),
                    Line::raw("1.0"),
                    Line::raw("code"),
                ]],
            )
            .selected(0);
            let geometry = table.render(Rect::new(2, 2, width, height), &mut buf, &theme);
            for (rect, _) in geometry.rows.iter().chain(&geometry.headers) {
                assert!(rect.x >= 2 && rect.right() <= 2 + width);
                assert!(rect.y >= 2 && rect.bottom() <= 2 + height);
            }
            assert_eq!(buf[(0, 0)].symbol(), "s");
            assert_eq!(buf[(2 + width, 2)].symbol(), " ");
        }
    }
}

#[test]
fn responsive_widths_fill_and_selection_paints_blank_tail_on_all_palettes() {
    for palette in [
        PaletteName::MisanthropicDark,
        PaletteName::MisanthropicLight,
    ] {
        let theme = Theme::new(palette, Tier::T2);
        let area = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(area);
        let geometry = DataTable::new(
            vec![
                Column::new("Name", Width::Fill(1)),
                Column::new("Version", Width::Fixed(10)).right(),
            ],
            vec![vec![Line::styled("name", theme.accent()), Line::raw("1.0")]],
        )
        .selected(0)
        .render(area, &mut buf, &theme);
        assert_eq!(geometry.rows[0].0.width, 80);
        for x in 0..80 {
            assert_eq!(buf[(x, 2)].bg, theme.row_selection().bg.unwrap());
        }
        assert_eq!(buf[(40, 23)].bg, theme.panel().bg.unwrap());
    }
}

#[test]
fn emoji_graphemes_are_not_split_and_fit_cells_are_not_ellipsized() {
    let theme = Theme::default();
    let mut buf = Buffer::empty(Rect::new(0, 0, 12, 4));
    let rows = vec![vec![Line::raw("👩‍💻ab")], vec![Line::raw("👩‍💻abc")]];
    DataTable::new(vec![Column::new("", Width::Fixed(4))], rows)
        .without_header()
        .render(Rect::new(0, 0, 4, 4), &mut buf, &theme);
    assert_eq!(buf[(0, 0)].symbol(), "👩‍💻");
    assert_eq!(buf[(3, 0)].symbol(), "b");
    assert_eq!(buf[(0, 1)].symbol(), "👩‍💻");
    assert_eq!(buf[(3, 1)].symbol(), "…");
}

#[test]
fn wide_glyph_continuations_keep_panel_and_selected_backgrounds() {
    let theme = Theme::default();
    let area = Rect::new(0, 0, 20, 6);
    let mut buffer = Buffer::empty(area);
    let rows = vec![
        vec![Line::styled("⚠ 界 👩‍💻", theme.warning())],
        vec![Line::styled("界 ⚠", theme.warning())],
    ];
    DataTable::new(vec![Column::new("Name", Width::Fill(1))], rows)
        .selected(1)
        .render(area, &mut buffer, &theme);
    for x in 0..area.width {
        assert_eq!(buffer[(x, 2)].bg, theme.panel().bg.unwrap());
        assert_eq!(buffer[(x, 3)].bg, theme.row_selection().bg.unwrap());
    }
}
