#![deny(unsafe_code)]
use super::*;
#[derive(Clone, Copy)]
pub(crate) struct HintEntry<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub priority: u8,
    pub is_help: bool,
}
#[derive(Debug)]
pub(crate) struct PlannedHint {
    pub x: u16,
    pub width: u16,
    pub original_index: usize,
    pub text: String,
}
fn hint_label(label: &str) -> std::borrow::Cow<'_, str> {
    let mut chars = label.chars();
    if let Some(first @ ('А'..='Я' | 'Ё')) = chars.next() {
        let rest = chars.as_str();
        if chars.next().is_none_or(|c| {
            matches!(c, 'а'..='я' | 'ё') || c.is_ascii_punctuation() || matches!(c, '…' | '—' | '–')
        }) {
            return format!("{}{rest}", first.to_lowercase()).into();
        }
    }
    label.into()
}

pub(crate) struct HintBar;
impl HintBar {
    /// M6 advertises only available actions. Filter before planning so other
    /// hints can use the space. The caller identifies the live submit key.
    pub fn gate_submit(entries: &mut Vec<HintEntry<'_>>, key: &str, enabled: bool) {
        if !enabled {
            entries.retain(|entry| entry.key != key);
        }
    }

    /// Reserve help first, then admit by priority. Display primary actions in
    /// catalog order, then numeric F keys, with help at the right edge.
    pub fn plan(width: u16, entries: &[HintEntry<'_>], tier: Tier) -> Vec<PlannedHint> {
        let mut order: Vec<_> = entries.iter().enumerate().collect();
        order.sort_by_key(|(_, e)| (e.key != "?", !e.is_help, e.priority));
        let mut out = Vec::new();
        let mut room = usize::from(width);
        for (i, e) in order {
            let key = display(e.key, tier);
            if key.is_empty() {
                continue;
            }
            let mut text = format!("{key}: {}", display(&hint_label(e.label), tier));
            if (e.is_help || e.key == "?") && text.width() > room {
                text = key.into_owned()
            }
            if text.width() <= room {
                let width = cells(text.width());
                room = room.saturating_sub(text.width() + 3);
                out.push(PlannedHint {
                    x: 0,
                    width,
                    original_index: i,
                    text,
                });
            }
        }
        out.sort_by_key(|h| {
            let e = &entries[h.original_index];
            let number = e.key.strip_prefix("F").and_then(|n| n.parse::<u16>().ok());
            (e.key == "?", e.is_help, number, h.original_index)
        });
        let mut x = 0u16;
        for h in &mut out {
            h.x = if entries[h.original_index].key == "?" {
                width - h.width
            } else {
                x
            };
            x = x.saturating_add(h.width).saturating_add(3);
        }
        out
    }
    /// Planned spans are relative; painted spans are absolute.
    pub fn paint(
        area: Rect,
        entries: &[HintEntry<'_>],
        modal: bool,
        theme: &Theme,
        buf: &mut Buffer,
    ) -> Vec<PlannedHint> {
        let mut a = area.intersection(buf.area);
        if a.is_empty() {
            return vec![];
        }
        a.height = 1;
        let s = SystemStyle(theme);
        let ink = s.base().patch(theme.hint_bar(modal));
        fill(a, ink, buf);
        let mut hints = Self::plan(a.width, entries, s.tier());
        let mut run = String::new();
        for h in &mut hints {
            h.x += a.x;
            if !run.is_empty() && entries[h.original_index].key != "?" {
                run.push_str(separator(s.tier()));
            }
            let gap = usize::from(h.x - a.x).saturating_sub(run.width());
            run.extend(std::iter::repeat_n(' ', gap));
            run.push_str(&h.text);
        }
        buf.set_string(a.x, a.y, run, ink);
        hints
    }
}

/// MC screens retain canonical action indices for mouse dispatch, even after rebinding.
pub(crate) struct McKeyBar;
impl McKeyBar {
    pub fn paint(
        area: Rect,
        slots: &[(String, &str, &str)],
        theme: &Theme,
        buf: &mut Buffer,
    ) -> Vec<PlannedHint> {
        let mut a = area.intersection(buf.area);
        if a.is_empty() {
            return vec![];
        }
        a.height = 1;
        let style = SystemStyle(theme);
        let ink = style.base().patch(theme.hint_bar(false));
        fill(a, ink, buf);
        let mut items: Vec<_> = slots
            .iter()
            .enumerate()
            .filter(|(_, (k, _, _))| !k.is_empty() && k != "—")
            .collect();
        items.sort_by_key(|(_, (key, _, _))| {
            key.strip_prefix("F")
                .and_then(|n| n.parse::<u16>().ok())
                .unwrap_or(u16::MAX)
        });
        // Try full words before authored compact synonyms. Never slice a label.
        for (numeric, short, space) in [(false, false, ": "), (true, false, ""), (true, true, "")] {
            let mut out = vec![];
            let mut used = 0;
            for &(i, (key, long, small)) in &items {
                let key = if numeric
                    && key
                        .strip_prefix("F")
                        .is_some_and(|n| n.parse::<u16>().is_ok())
                {
                    &key[1..]
                } else {
                    key.as_str()
                };
                let key = display(key, style.tier());
                let label = display(if short { small } else { long }, style.tier());
                let text = format!("{key}{space}{label}");
                used += text.width();
                out.push((i, key.width(), text));
            }
            let available = usize::from(a.width);
            if !short && used + out.len().saturating_sub(1) > available {
                continue;
            }
            // Exceptionally long custom chords: drop whole slots before the exit action.
            while used + out.len().saturating_sub(1) > available {
                used -= out.remove(out.len().saturating_sub(2)).2.width();
            }
            let gaps = out.len().saturating_sub(1).max(1);
            let spare = available - used;
            let mut x = a.x;
            let mut spans = Vec::new();
            for (index, (original_index, key_width, text)) in out.into_iter().enumerate() {
                let width = cells(text.width());
                buf.set_string(x, a.y, &text, ink);
                buf.set_style(
                    Rect::new(x, a.y, cells(key_width), 1),
                    ink.add_modifier(Modifier::BOLD),
                );
                spans.push(PlannedHint {
                    x,
                    width,
                    original_index,
                    text,
                });
                x = x
                    .saturating_add(width)
                    .saturating_add(cells(spare / gaps + usize::from(index < spare % gaps)));
            }
            return spans;
        }
        vec![]
    }
}

#[test]
fn catalog_before_numeric_functions_and_reserved_help() {
    let entries = ["F12", "?", "F2", "z", "F10", "a"].map(|key| HintEntry {
        key,
        label: "Go",
        priority: 0,
        is_help: key == "?",
    });
    let hints = HintBar::plan(80, &entries, Tier::T3);
    assert_eq!(
        hints.iter().map(|h| h.original_index).collect::<Vec<_>>(),
        [3, 5, 2, 4, 0, 1]
    );
    assert_eq!(hints.last().unwrap().x, 75);
    assert_eq!(HintBar::plan(5, &entries, Tier::T0)[0].text, "?: Go");
}

#[test]
fn right_aligned_help_has_no_dangling_separator() {
    let entries = ["Tab", "F2", "?"].map(|key| HintEntry {
        key,
        label: "Go",
        priority: 0,
        is_help: key == "?",
    });
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 1));
    let theme = Theme::default();
    HintBar::paint(buf.area, &entries, false, &theme, &mut buf);
    let row: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert_eq!(
        row,
        format!(
            "Tab: Go{}F2: Go{:19}?: Go",
            separator(SystemStyle(&theme).tier()),
            ""
        )
    );
}

#[test]
fn russian_hint_initials_preserve_acronyms_and_english() {
    for (label, expected) in [
        ("Сохранить файл", "сохранить файл"),
        ("Ёлка", "ёлка"),
        ("Я", "я"),
        ("Я…", "я…"),
        ("М6", "М6"),
        ("США", "США"),
        ("Git", "Git"),
        ("UTF-8", "UTF-8"),
        ("Help", "Help"),
    ] {
        let entry = HintEntry {
            key: "k",
            label,
            priority: 0,
            is_help: false,
        };
        assert_eq!(
            HintBar::plan(80, &[entry], Tier::T3)[0].text,
            format!("k: {expected}")
        );
    }
}
