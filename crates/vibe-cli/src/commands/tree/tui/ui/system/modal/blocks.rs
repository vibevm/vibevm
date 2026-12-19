#![deny(unsafe_code)]
use super::*;
use form::Form;
impl ModalBlock<'_> {
    pub(super) fn natural(&self, tier: Tier) -> usize {
        let w = |v: &str| display(v, tier).width();
        let marker = usize::from(tier == Tier::T0);
        match self {
            Self::Heading(v) | Self::Paragraph(v) | Self::Warning(v) | Self::Note(v) => {
                v.lines().map(w).max().unwrap_or(0)
                    + if matches!(self, Self::Warning(_)) {
                        2
                    } else {
                        0
                    }
            }
            Self::KeyValue(pairs) => {
                pairs.iter().map(|p| w(p.0)).max().unwrap_or(0)
                    + 2
                    + pairs.iter().map(|p| w(p.1)).max().unwrap_or(0)
            }
            Self::RadioRow { options, caption } => {
                (options.iter().map(|o| w(o.0) + 4).sum::<usize>()
                    + 3 * options.len().saturating_sub(1))
                .max(caption.map_or(0, |c| w(c) + 4))
            }
            Self::Fields(fields) => Form::natural(fields, tier),
            Self::MenuItems(items) => items
                .iter()
                .map(|i| {
                    i.group
                        .map_or(0, w)
                        .max(marker + w(i.label) + w(i.key) + 2 + 2 * usize::from(i.danger))
                })
                .max()
                .unwrap_or(0),
            Self::ListRows(items) => items.iter().map(|i| marker + w(i.label)).max().unwrap_or(0),
        }
    }
    pub(super) fn rows(&self, width: usize, s: &SystemStyle<'_>, item: &mut usize) -> Vec<Row> {
        let tier = s.tier();
        let clip = |v: &str, w: usize| wrap::truncate_tail(v, w, tier);
        let mut rows = Vec::new();
        match self {
            Self::Heading(v) | Self::Paragraph(v) | Self::Note(v) | Self::Warning(v) => {
                let (lines, style) = match self {
                    Self::Warning(_) => (
                        wrap::wrap_indented("! ", 2, &display(v, tier), width),
                        s.warning(),
                    ),
                    _ => (
                        wrap::wrap_text(&display(v, tier), width),
                        match self {
                            Self::Heading(_) => s.heading(),
                            Self::Note(_) => s.muted(),
                            _ => s.text(),
                        },
                    ),
                };
                rows.extend(lines.into_iter().map(|l| Row::from(Line::styled(l, style))));
            }
            Self::KeyValue(pairs) => {
                let n = pairs
                    .iter()
                    .map(|p| display(p.0, tier).width())
                    .max()
                    .unwrap_or(0)
                    .min(width.saturating_sub(3) / 2);
                for (key, value) in pairs {
                    let k = clip(key, n);
                    let gap = " ".repeat(n + 2 - k.width());
                    rows.push(
                        Line::from(vec![
                            Span::styled(format!("{k}{gap}"), s.muted()),
                            Span::styled(clip(value, width.saturating_sub(n + 2)), s.subtle()),
                        ])
                        .into(),
                    );
                }
            }
            Self::Fields(fields) => {
                for (line, focus) in Form::lines(fields, width, s) {
                    rows.push(Row {
                        line,
                        focus,
                        ..Default::default()
                    })
                }
            }
            Self::RadioRow { options, caption } => {
                let mut line = Line::default();
                for &(label, selected) in options {
                    let mark = if !selected {
                        " "
                    } else if s.mono() {
                        "*"
                    } else {
                        "•"
                    };
                    let text = clip(&format!("({mark}) {label}"), width);
                    if line.width() > 0 {
                        if line.width() + 3 + text.width() > width {
                            rows.push(std::mem::take(&mut line).into());
                        } else {
                            line.spans.push(Span::raw("   "));
                        }
                    }
                    line.spans.push(Span::styled(
                        text,
                        if selected { s.heading() } else { s.subtle() },
                    ));
                }
                if line.width() > 0 {
                    rows.push(line.into());
                }
                if let Some(cap) = caption {
                    for text in wrap::wrap_indented("    ", 4, &display(cap, tier), width) {
                        rows.push(Line::styled(text, s.muted()).into());
                    }
                }
            }
            Self::ListRows(items) => {
                for i in items {
                    let text = clip(i.label, width - usize::from(i.active && s.mono()));
                    let line = Line::styled(text, if i.active { s.active() } else { s.text() });
                    rows.push(Row {
                        line,
                        item: Some(*item),
                        active: i.active,
                        focus: false,
                    });
                    *item += 1;
                }
            }
            Self::MenuItems(items) => {
                for i in items {
                    if let Some(group) = i.group {
                        let mut label = clip(group, width);
                        if label.width() + 2 < width {
                            let n = width - label.width() - 2;
                            label.push_str("  ");
                            label.push_str(&if s.mono() { "-" } else { "─" }.repeat(n));
                        }
                        rows.push(Line::styled(label, s.muted()).into());
                    }
                    let room = width - usize::from(i.active && s.mono());
                    let key = display(i.key, tier);
                    let key = if key.width() + 3 <= room {
                        key.into_owned()
                    } else {
                        String::new()
                    };
                    let label = if i.danger {
                        format!("! {}", i.label)
                    } else {
                        i.label.to_owned()
                    };
                    let label = clip(
                        &label,
                        room.saturating_sub(key.width() + 2 * usize::from(!key.is_empty())),
                    );
                    let gap = " ".repeat(room - label.width() - key.width());
                    let ink = if i.active {
                        s.active()
                    } else if i.danger {
                        s.danger()
                    } else {
                        s.text()
                    };
                    let line = Line::from(vec![
                        Span::styled(label, ink),
                        Span::raw(gap),
                        Span::styled(
                            key,
                            if i.active {
                                s.active()
                            } else {
                                s.0.key_label()
                            },
                        ),
                    ]);
                    rows.push(Row {
                        line,
                        item: Some(*item),
                        active: i.active,
                        focus: false,
                    });
                    *item += 1;
                }
            }
        }
        rows
    }
}
