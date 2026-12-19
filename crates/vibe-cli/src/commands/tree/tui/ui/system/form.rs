#![deny(unsafe_code)]
use super::*;
use ratatui_core::text::{Line, Span};
#[derive(Clone, Copy)]
pub(crate) struct FormField<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub placeholder: &'a str,
    pub caption: Option<&'a str>,
    pub focused: bool,
    pub enabled: bool,
}

/// M10: keep a disabled submit button visible and explain why in the form.
/// Use the same enabled flag with M6 `HintBar::gate_submit` so the footer
/// advertises submission only when the form can actually be submitted.
pub(crate) struct Form;
impl Form {
    pub(super) fn natural(fields: &[FormField<'_>], tier: Tier) -> usize {
        let w = |v: &str| display(v, tier).width();
        let labels = fields.iter().map(|f| w(f.label)).max().unwrap_or(0);
        labels
            + 6
            + fields
                .iter()
                .map(|f| {
                    w(f.value)
                        .max(w(f.placeholder))
                        .max(w(f.caption.unwrap_or_default()))
                })
                .max()
                .unwrap_or(0)
    }
    pub(super) fn lines(
        fields: &[FormField<'_>],
        width: usize,
        s: &SystemStyle<'_>,
    ) -> Vec<(Line<'static>, bool)> {
        let tier = s.tier();
        let label = fields
            .iter()
            .map(|f| display(f.label, tier).width())
            .max()
            .unwrap_or(0)
            .min(width.saturating_sub(7));
        let mut lines = Vec::new();
        let focus = fields.iter().position(|f| f.enabled && f.focused);
        for (i, f) in fields.iter().enumerate() {
            let focused = focus == Some(i);
            let name = wrap::truncate_tail(f.label, label, tier);
            let ink = if focused {
                s.active()
            } else if f.enabled {
                s.text()
            } else {
                s.muted()
            };
            let value = wrap::truncate_tail(
                if f.value.is_empty() {
                    f.placeholder
                } else {
                    f.value
                },
                width.saturating_sub(label + 6),
                tier,
            );
            let value_ink = if f.value.is_empty() { s.muted() } else { ink };
            let lead = format!("{name}{}", " ".repeat(label + 2 - name.width()));
            lines.push((
                Line::from(vec![
                    Span::styled(lead, s.subtle()),
                    Span::styled("[ ", ink),
                    Span::styled(value, value_ink),
                    Span::styled(" ]", ink),
                ]),
                focused,
            ));
            if let Some(cap) = f.caption {
                let indent = (label + 4).min(width.saturating_sub(1));
                for line in
                    wrap::wrap_indented(&" ".repeat(indent), indent, &display(cap, tier), width)
                {
                    lines.push((Line::styled(line, s.muted()), false));
                }
            }
        }
        lines
    }
    pub fn paint(area: Rect, fields: &[FormField<'_>], theme: &Theme, buf: &mut Buffer) {
        let a = area.intersection(buf.area);
        for (y, (line, _)) in
            (a.y..a.bottom()).zip(Self::lines(fields, a.width.into(), &SystemStyle(theme)))
        {
            buf.set_line(a.x, y, &line, a.width);
        }
    }
}

#[test]
fn focused_placeholder_is_muted_between_active_brackets() {
    let theme = Theme::default();
    let s = SystemStyle(&theme);
    let render = |value| {
        let field = FormField {
            label: "Name",
            value,
            placeholder: "v1.0.0",
            caption: None,
            focused: true,
            enabled: true,
        };
        Form::lines(&[field], 32, &s).remove(0).0.spans
    };
    let empty = render("");
    let filled = render("v1.0.0");
    assert_eq!(empty[1].style, s.active());
    assert_eq!(empty[3].style, s.active());
    assert_eq!(empty[2].style, s.muted());
    assert_eq!(filled[2].style, s.active());
    assert_ne!(empty[2].style.fg, filled[2].style.fg);
}
