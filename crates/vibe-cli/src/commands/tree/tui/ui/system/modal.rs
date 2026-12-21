#![deny(unsafe_code)]
use super::super::{
    Window,
    hit_map::HitTarget,
    modal_frame::{self, MODAL_BUTTON_GAP, ModalAir, render_centered_buttons},
};
use super::*;
use form::FormField;
use hint_bar::{HintBar, HintEntry, PlannedHint};
use ratatui_core::text::{Line, Span};
mod blocks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModalKind {
    Confirm,
    Danger,
    Form,
    List,
    Menu,
    Message,
}
/// M1 confirmations name the action with a verb and object. The dismiss
/// label describes the alternative without repeating the action verb.
pub(crate) struct ModalButton<'a> {
    pub label: &'a str,
    pub destructive: bool,
    pub enabled: bool,
}
pub(crate) struct ModalSpec<'a> {
    pub kind: ModalKind,
    pub title: &'a str,
    pub blocks: Vec<ModalBlock<'a>>,
    pub buttons: Vec<ModalButton<'a>>,
    pub focused_button: usize,
    pub max_width: u16,
    pub max_height: u16,
    pub hint_entries: Vec<HintEntry<'a>>,
}
pub(crate) struct MenuItem<'a> {
    pub group: Option<&'a str>,
    pub label: &'a str,
    pub key: &'a str,
    pub danger: bool,
    pub active: bool,
}
pub(crate) struct ListRow<'a> {
    pub label: &'a str,
    pub active: bool,
}
pub(crate) enum ModalBlock<'a> {
    Heading(&'a str),
    Paragraph(&'a str),
    KeyValue(Vec<(&'a str, &'a str)>),
    Warning(&'a str),
    Note(&'a str),
    RadioRow {
        options: Vec<(&'a str, bool)>,
        caption: Option<&'a str>,
    },
    Fields(Vec<FormField<'a>>),
    MenuItems(Vec<MenuItem<'a>>),
    ListRows(Vec<ListRow<'a>>),
}

#[derive(Default)]
struct Row {
    line: Line<'static>,
    active: bool,
    focus: bool,
    item: Option<usize>,
}
impl From<Line<'static>> for Row {
    fn from(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }
}
#[derive(Default)]
pub(crate) struct ModalLayout {
    pub outer: Rect,
    pub body: Rect,
    pub button_row: Rect,
    pub offset: usize,
    pub total_rows: usize,
    /// Original button order. Disabled and invisible buttons have empty rects.
    pub buttons: Vec<Rect>,
    pub items: Vec<(usize, Rect)>,
    pub hints: Vec<PlannedHint>,
    rows: Vec<Row>,
    title: Line<'static>,
    labels: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ModalPlacement {
    #[default]
    Centered,
    Anchored {
        anchor_x: u16,
        anchor_y: u16,
        prefer_below: bool,
    },
}

pub(crate) struct Modal;
impl Modal {
    pub fn measure(viewport: Rect, spec: &ModalSpec<'_>, theme: &Theme) -> ModalLayout {
        Self::measure_at(viewport, spec, 0, theme)
    }
    fn measure_at(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        theme: &Theme,
    ) -> ModalLayout {
        Self::measure_placed(viewport, spec, scroll, ModalPlacement::Centered, theme)
    }
    pub fn measure_placed(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        placement: ModalPlacement,
        theme: &Theme,
    ) -> ModalLayout {
        let s = SystemStyle(theme);
        let tier = s.tier();
        let danger = spec.kind == ModalKind::Danger;
        let prefix = match (danger, s.mono()) {
            (false, _) => "",
            (_, true) => "! ",
            _ => "⚠ ",
        };
        let title = format!("{prefix}{}", display(spec.title, tier));
        let mut labels: Vec<_> = spec
            .buttons
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let mark = if s.mono() && b.enabled && spec.focused_button == i {
                    "> "
                } else {
                    ""
                };
                format!("{mark}[ {} ]", display(b.label, tier))
            })
            .collect();
        let button_count = labels.len();
        let slots = button_count.saturating_sub(1);
        let button_width =
            labels.iter().map(|l| l.width()).sum::<usize>() + usize::from(MODAL_BUTTON_GAP) * slots;
        let natural = spec
            .blocks
            .iter()
            .map(|b| b.natural(tier))
            .max()
            .unwrap_or(0)
            .max(button_width);
        let width = cells((natural + 6).max(title.width() + 4).max(24))
            .min(spec.max_width)
            .min(viewport.width.saturating_sub(2));
        let limit = spec.max_height.min(viewport.height.saturating_sub(2));
        if width < 5 || limit < 3 {
            return ModalLayout::default();
        }
        let title = Line::styled(
            wrap::truncate_tail(&title, usize::from(width - 4), tier),
            s.modal_title(danger),
        );
        let available = Rect::new(0, 0, width - 2, limit - 2);
        let minimum = 16.max(cells(button_width.min(usize::from(width - 2))));
        let cols = usize::from(
            ModalAir::for_inner(available, 0, 0, minimum)
                .content_rect(available)
                .width,
        );
        // Keep complete hit regions even when localized labels exceed the cap.
        if button_width > cols && button_count > 0 {
            let budget = cols.saturating_sub(slots);
            // The shared renderer omits empty labels. Never let a later action
            // inherit a preceding button's hit index on a tiny viewport.
            if budget < button_count {
                return ModalLayout::default();
            }
            let mut remaining = budget;
            let mut count = button_count;
            let mut order: Vec<_> = (0..count).collect();
            order.sort_by_key(|&i| labels[i].width());
            for i in order {
                let w = remaining / count;
                labels[i] = wrap::truncate_tail(&labels[i], w, tier);
                remaining -= labels[i].width();
                count -= 1;
            }
        }
        let mut item = 0;
        let groups: Vec<_> = spec
            .blocks
            .iter()
            .map(|b| b.rows(cols, &s, &mut item))
            .filter(|g| !g.is_empty())
            .collect();
        let controls = usize::from(button_count > 0);
        let n = groups.iter().map(Vec::len).sum::<usize>() + controls;
        let gaps = (groups.len() + controls).saturating_sub(1);
        let air = ModalAir::for_inner(available, cells(n), cells(gaps), minimum);
        let height = cells(n + gaps * usize::from(air.block_gap) + 2 * usize::from(air.pad_y) + 2)
            .min(limit);
        let outer = match placement {
            ModalPlacement::Centered => Window::popup_rect(viewport, width, height),
            ModalPlacement::Anchored {
                anchor_x,
                anchor_y,
                prefer_below,
            } => {
                // Width and height already reserve one cell on each side.
                let x = anchor_x.clamp(viewport.x + 1, viewport.right() - width - 1);
                let last = viewport.bottom() - height - 1;
                let below = anchor_y.saturating_add(1);
                let y = if prefer_below && below <= last {
                    below
                } else {
                    anchor_y.saturating_sub(height)
                };
                Rect::new(x, y.clamp(viewport.y + 1, last), width, height)
            }
        };
        let content = air.content_rect(Rect::new(outer.x + 1, outer.y + 1, width - 2, height - 2));
        let button_row = Rect {
            y: content.bottom().saturating_sub(controls as u16),
            height: controls as u16,
            ..content
        };
        let body = Rect {
            height: content
                .height
                .saturating_sub(controls as u16 * (1 + air.block_gap)),
            ..content
        };
        let mut rows = Vec::new();
        for group in groups {
            if !rows.is_empty() && air.block_gap > 0 {
                rows.push(Row::default());
            }
            rows.extend(group);
        }
        let total_rows = rows.len();
        let visible = usize::from(body.height);
        let mut offset = scroll.min(total_rows.saturating_sub(visible));
        if let Some(i) = rows.iter().position(|r| r.active || r.focus) {
            offset = offset.min(i).max((i + 1).saturating_sub(visible));
        }
        ModalLayout {
            outer,
            body,
            button_row,
            title,
            rows,
            labels,
            total_rows,
            offset,
            ..Default::default()
        }
    }
    pub fn paint(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> ModalLayout {
        Self::paint_scrolled(viewport, spec, 0, theme, buf)
    }
    pub fn paint_scrolled(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> ModalLayout {
        Self::paint_placed(viewport, spec, scroll, ModalPlacement::Centered, theme, buf)
    }
    pub fn paint_placed(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        placement: ModalPlacement,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> ModalLayout {
        Self::paint_rows(viewport, spec, scroll, theme, buf, true, placement)
    }
    /// A caller painting a scroll footer supplies its own overflow cues.
    pub fn paint_with_scroll_footer(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> ModalLayout {
        Self::paint_rows(
            viewport,
            spec,
            scroll,
            theme,
            buf,
            false,
            ModalPlacement::Centered,
        )
    }
    fn paint_rows(
        viewport: Rect,
        spec: &ModalSpec<'_>,
        scroll: usize,
        theme: &Theme,
        buf: &mut Buffer,
        edge_arrows: bool,
        placement: ModalPlacement,
    ) -> ModalLayout {
        let viewport = viewport.intersection(buf.area);
        let mut layout = Self::measure_placed(viewport, spec, scroll, placement, theme);
        if layout.outer.is_empty() {
            return layout;
        }
        let s = SystemStyle(theme);
        let _ = Window::paint_popup(
            viewport,
            buf,
            std::mem::take(&mut layout.title),
            layout.outer,
            s.modal_border(spec.kind == ModalKind::Danger),
            theme,
            true,
        );
        let body = layout.body;
        for (y, r) in (body.y..body.bottom()).zip(layout.rows.iter().skip(layout.offset)) {
            let rect = Rect {
                y,
                height: 1,
                ..body
            };
            if let Some(i) = r.item {
                layout.items.push((i, rect));
            }
            let a = if r.active {
                cursor::paint_row_bg(rect, cursor::CursorState::Active, theme, buf)
            } else {
                rect
            };
            buf.set_line(a.x, y, &r.line, a.width);
        }
        if edge_arrows && layout.total_rows > body.height as usize && !body.is_empty() {
            let x = layout.outer.right() - 1;
            if layout.offset > 0 {
                buf.set_string(
                    x,
                    body.y,
                    if s.mono() { "^" } else { "↑" },
                    theme.key_label(),
                );
            }
            if layout.offset + usize::from(body.height) < layout.total_rows {
                buf.set_string(
                    x,
                    body.bottom() - 1,
                    if s.mono() { "v" } else { "↓" },
                    theme.key_label(),
                );
            }
        }
        let buttons: Vec<_> = spec
            .buttons
            .iter()
            .zip(&layout.labels)
            .enumerate()
            .map(|(i, (b, label))| modal_frame::ModalButton {
                label,
                style: if !b.enabled {
                    theme.button_disabled()
                } else if spec.focused_button == i {
                    s.button_focused()
                } else if b.destructive {
                    theme.button_danger(false)
                } else {
                    theme.button_default()
                },
                hit: Some(HitTarget::Block),
            })
            .collect();
        layout.buttons = render_centered_buttons(layout.button_row, buf, &buttons, None);
        layout.buttons.resize(buttons.len(), Rect::default());
        for (rect, b) in layout.buttons.iter_mut().zip(&spec.buttons) {
            if !b.enabled {
                *rect = Rect::default();
            }
        }
        if !spec.hint_entries.is_empty() {
            layout.hints = HintBar::paint(
                Rect {
                    y: viewport.bottom() - 1,
                    height: 1,
                    ..viewport
                },
                &spec.hint_entries,
                true,
                theme,
                buf,
            );
        }
        layout
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    fn popup(viewport: Rect, x: u16, y: u16, wide: bool) -> ModalLayout {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
        let spec = ModalSpec {
            kind: ModalKind::Menu, title:"Changes",
            blocks: vec![ModalBlock::ListRows((0..10).map(|_| ListRow {
                label: if wide { "A very long change description which exceeds the width of a narrow terminal" } else { "Accept" }, active:false,
            }).collect())],
            buttons:vec![ModalButton {label:"Close",destructive:false,enabled:true}],
            focused_button:0,max_width:64,max_height:9,hint_entries:vec![],
        };
        let placement = ModalPlacement::Anchored {
            anchor_x: x,
            anchor_y: y,
            prefer_below: true,
        };
        let measured = Modal::measure_placed(viewport, &spec, 2, placement, &theme);
        let mut buf = Buffer::empty(viewport);
        let painted = Modal::paint_placed(viewport, &spec, 2, placement, &theme, &mut buf);
        assert_eq!(measured.outer, painted.outer);
        painted
    }
    #[test]
    fn below_and_flipped_above() {
        let v = Rect::new(4, 6, 100, 36);
        let below = popup(v, 19, 12, false).outer;
        assert_eq!((below.x, below.y), (19, 13));
        assert_eq!(popup(v, 19, 40, false).outer.bottom(), 40);
    }
    #[test]
    fn right_edge_and_narrow_viewport() {
        let v = Rect::new(5, 3, 100, 30);
        assert_eq!(popup(v, 102, 7, false).outer.right(), v.right() - 1);
        let narrow = popup(Rect::new(0, 0, 64, 24), 63, 23, true).outer;
        assert_eq!((narrow.x, narrow.width, narrow.bottom()), (1, 62, 23));
    }
    #[test]
    fn scrolled_hit_rects_follow_anchor() {
        let p = popup(Rect::new(0, 0, 100, 36), 12, 8, false);
        assert_eq!(p.offset, 2);
        assert_eq!(
            p.items[0],
            (
                2,
                Rect {
                    height: 1,
                    ..p.body
                }
            )
        );
        let b = p.buttons[0];
        assert!(!b.is_empty());
        assert_eq!(b.intersection(p.button_row), b);
        assert_eq!(p.button_row.intersection(p.outer), p.button_row);
    }
}
