#![deny(unsafe_code)]
use super::super::theme::{Role, Theme, Tier};
use super::danger_modal::*;
use super::hit_map::{HitMap, HitTarget};
use super::system::wrap::{display, wrap_text};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConfirmTone {
    #[default]
    Danger,
    Normal,
}
#[derive(Debug, Clone)]
pub struct DangerRow {
    pub glyph: String,
    pub glyph_role: Role,
    pub name: String,
    pub detail: String,
    pub status: String,
    pub status_role: Role,
}

fn glyph(text: &str, tier: Tier) -> String {
    if tier == Tier::T0 {
        match text {
            "‖" => return "||".into(),
            "⊘" => return "x".into(),
            "↺" => return "~".into(),
            "◆" => return "!".into(),
            "⠹" | "⠼" => return "*".into(),
            _ => {}
        }
    }
    display(text, tier).into_owned()
}
// Unlike prose, paths must retain punctuation and consecutive spaces even on T0.
fn literal_lines(text: &str, cols: usize) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut lines = vec![];
    let mut current = String::new();
    let mut used = 0;
    for g in text.graphemes(true) {
        if used + g.width() > cols || g == "\n" {
            lines.push(std::mem::take(&mut current));
            used = 0;
        }
        if g != "\n" {
            current.push_str(g);
            used += g.width();
        }
    }
    lines.push(current);
    lines
}
impl DangerModal {
    pub fn with_alternate(mut self, label: &str, focused: bool) -> Self {
        self.rich.alternate = Some((label.into(), focused));
        self
    }
    pub fn with_fields(
        mut self,
        fields: Vec<(String, String)>,
        footnote: String,
        anchor: (u16, u16),
    ) -> Self {
        self.rich.fields = fields;
        self.rich.footnote = Some(footnote);
        self.rich.anchor = Some(anchor);
        self
    }
    pub fn has_anchor(&self) -> bool {
        self.rich.anchor.is_some()
    }
    pub fn with_secondary_summary(mut self) -> Self {
        self.rich.secondary = true;
        self
    }
    pub fn with_reason(mut self, label: &str, reason: &str) -> Self {
        self.rich.reason = Some((label.into(), reason.into()));
        self
    }

    pub(super) fn lines(&self, t: &Theme, cols: usize) -> Vec<Line<'_>> {
        let r = &self.rich;
        let tier = t.tier();

        let mut lines = vec![];
        for s in std::iter::once(&self.headline)
            .chain(&self.summary)
            .filter(|s| !s.is_empty())
        {
            for text in wrap_text(&display(s, tier), cols) {
                lines.push(Line::styled(
                    text,
                    if r.secondary && !lines.is_empty() {
                        t.key_desc()
                    } else {
                        t.text()
                    },
                ));
            }
        }
        if let Some((highlight, role)) = &r.highlight {
            let text = display(highlight, tier);
            let last = lines.last_mut();
            if let Some(line) = last
                && line.width() + 1 + text.width() <= cols
            {
                if r.fields.is_empty() {
                    line.style = t.key_desc();
                }
                line.spans.push(Span::styled(
                    format!(" {text}"),
                    if r.fields.is_empty() {
                        t.role_fg(*role)
                    } else {
                        t.role_fg_bold(*role)
                    },
                ));
            } else {
                lines.extend(
                    wrap_text(&text, cols)
                        .into_iter()
                        .map(|s| Line::styled(s, t.role_fg(*role))),
                );
            }
        }
        if !r.fields.is_empty() {
            lines.push(Line::default());
            for (index, (label, value)) in r.fields.iter().enumerate() {
                let margin = 10.min(cols.saturating_sub(2));
                let style = if index == 0 {
                    t.role_fg_bold(Role::Text)
                } else {
                    t.key_desc()
                };
                let value = if index == 0 {
                    value.clone()
                } else {
                    display(value, tier).into_owned()
                };
                for (n, text) in literal_lines(&value, cols - margin).into_iter().enumerate() {
                    let label = if n == 0 && label.width() < margin {
                        label.as_str()
                    } else {
                        ""
                    };
                    let pad = " ".repeat(margin.saturating_sub(1 + label.width()));
                    lines.push(
                        Line::from(vec![
                            Span::styled(format!(" {label}{pad}"), t.dim()),
                            Span::styled(text, style),
                        ])
                        .style(t.surface_raised()),
                    );
                }
            }
        }
        if let Some(sub) = &r.sub {
            lines.extend(
                literal_lines(sub, cols)
                    .into_iter()
                    .map(|s| Line::styled(s, t.role_fg_bold(Role::Text))),
            );
        }
        if let Some((header, rows, summary)) = &r.affected {
            lines.push(Line::default());
            let bg = t.surface_raised();
            if !header.is_empty() {
                lines.push(Line::styled(
                    format!(" {}", display(header, tier)),
                    bg.patch(t.role_fg_bold(Role::Subtext)),
                ));
            }
            for row in rows {
                let mut spans = vec![Span::raw("  ")];
                if !row.glyph.is_empty() {
                    spans.push(Span::styled(
                        format!("{} ", glyph(&row.glyph, tier)),
                        t.role_fg_bold(row.glyph_role),
                    ));
                }
                let pad = if row.glyph.is_empty() {
                    10usize
                } else if r.tone == ConfirmTone::Normal {
                    18
                } else {
                    14
                };
                spans.push(Span::styled(&row.name, t.role_fg_bold(Role::Text)));
                spans.push(Span::raw(
                    " ".repeat(pad.saturating_sub(row.name.width()).max(1)),
                ));
                spans.push(Span::styled(&row.detail, t.dim()));
                let used: usize = spans.iter().map(Span::width).sum();
                spans.push(Span::raw(
                    " ".repeat(cols.saturating_sub(used + row.status.width() + 2)),
                ));
                spans.push(Span::styled(&row.status, t.role_fg(row.status_role)));
                lines.push(Line::from(spans).style(bg));
            }
            if let Some(s) = summary {
                lines.push(Line::styled(
                    format!(
                        "  {}",
                        display(s, tier).replace("⊘", if tier == Tier::T0 { "x" } else { "⊘" })
                    ),
                    bg.patch(t.dim()),
                ));
            }
        }
        if !r.notes.is_empty() {
            lines.push(Line::default());
        }
        for (glyph, role, note) in &r.notes {
            let prefix = if glyph.is_empty() {
                String::new()
            } else {
                format!("{} ", self::glyph(glyph, tier))
            };
            let style = if *role == Role::Muted {
                t.dim()
            } else {
                t.key_desc()
            };
            for (i, s) in wrap_text(
                &display(note, tier),
                cols.saturating_sub(prefix.width()).max(1),
            )
            .into_iter()
            .enumerate()
            {
                let lead = if i == 0 {
                    prefix.clone()
                } else {
                    " ".repeat(prefix.width())
                };
                lines.push(Line::from(vec![
                    Span::styled(lead, t.role_fg(*role)),
                    Span::styled(s, style),
                ]));
            }
        }
        if let Some((label, value)) = &r.reason {
            lines.push(Line::from(vec![
                Span::styled(format!("{label}: "), t.dim()),
                Span::styled(display(value, tier), t.role_fg(Role::Gold)),
            ]));
        }
        lines
    }
    pub(super) fn paint_content(
        &self,
        inner: Rect,
        buf: &mut Buffer,
        t: &Theme,
        state: &DangerModalState,
        mut hits: Option<&mut HitMap>,
        lines: Vec<Line<'_>>,
    ) {
        let tier = t.tier();
        let ascii = tier == Tier::T0;
        let x = inner.x + 2;
        let cols = usize::from(inner.width - 4);
        let extra = self.rich.footnote.is_some() && inner.height >= 7;
        let by = inner.bottom() - if extra { 5 } else { 3 };
        if extra && let Some(note) = &self.rich.footnote {
            let mark = if ascii { "[ ]" } else { "□" };
            let text = display(note, tier);
            buf.set_stringn(x, by + 3, format!("{mark} {text}"), cols, t.dim());
        }
        for (y, line) in (inner.y + 1..by).zip(lines) {
            buf.set_style(Rect::new(x, y, cols as u16, 1), line.style);
            buf.set_line(x, y, &line, cols as u16);
        }
        let tr = |en, ru| self.lang.tr(en, ru);
        let yes = state.confirmed_selected;
        let cancel = self
            .cancel_label
            .as_deref()
            .unwrap_or(tr("Cancel", "Отмена"));
        let confirm = self
            .confirm_label
            .as_deref()
            .unwrap_or(tr("Delete", "Удалить"));
        let normal = self.rich.tone == ConfirmTone::Normal;
        let label = |s: &str, focused: bool| {
            if ascii {
                format!("{}[{s}]", if focused { ">" } else { "" })
            } else if focused {
                format!("▸ {s} ")
            } else {
                format!(" {s} ")
            }
        };
        let alt = self.rich.alternate.as_ref();
        let no = label(cancel, !yes && !alt.is_some_and(|v| v.1));
        let ok = label(confirm, yes);
        let mut bx = x + cols.saturating_sub(no.width() + ok.width() + 3) as u16;
        let mut buttons = vec![
            (
                false,
                no,
                if normal && yes {
                    t.surface_band().patch(t.key_desc())
                } else {
                    t.cancel_button(!yes)
                },
            ),
            (
                true,
                ok,
                if normal {
                    t.section_badge(Role::Iris)
                } else {
                    t.danger_button(yes)
                },
            ),
        ];
        if normal {
            buttons.reverse();
        }
        if let Some((text, focused)) = alt {
            let third = label(text, *focused);
            bx = bx.saturating_sub(third.width() as u16 + 3).max(x);
            buttons.insert(
                1,
                (
                    false,
                    third,
                    if *focused {
                        t.section_badge(Role::Iris)
                    } else {
                        t.surface_band()
                    },
                ),
            );
        }
        for (approve, label, style) in buttons {
            if bx >= inner.right() - 2 {
                break;
            }
            let end = buf
                .set_stringn(bx, by, &label, (inner.right() - 2 - bx) as usize, style)
                .0;
            if usize::from(end - bx) == label.width()
                && let Some(map) = hits.as_deref_mut()
            {
                map.push(
                    Rect::new(bx, by, end - bx, 1),
                    HitTarget::Danger {
                        prompt: state.id,
                        approve,
                    },
                );
            }
            bx = end.saturating_add(3);
        }
        let verb = if let Some((text, true)) = alt {
            text.as_str()
        } else if yes {
            confirm
        } else {
            tr("cancel", "отмена")
        };
        let legend = format!(
            "Enter — {} · {}",
            verb.to_lowercase(),
            tr(
                "Tab — switch · Esc — cancel",
                "Tab — к кнопке · Esc — отмена"
            )
        );
        let legend = legend.as_str();
        let legend = display(legend, tier);
        let start = x
            .min(inner.right().saturating_sub(legend.width() as u16))
            .max(inner.x);
        buf.set_stringn(
            start,
            by + 2,
            legend,
            (inner.right() - start) as usize,
            t.dim(),
        );
    }
}
