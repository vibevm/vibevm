#![deny(unsafe_code)]
use super::*;
impl Viewer {
    pub fn draw(
        &self,
        a: Rect,
        b: &mut Buffer,
        t: &Theme,
        h: &mut HitMap,
        l: UiLang,
        keys: &crate::commands::workspace_tui::log::live_keys::LiveKeys,
        owner_hints: Option<Rect>,
    ) {
        if a.height < 2 || a.width == 0 {
            return;
        }
        let (p, n) = (self.pos(), self.first + self.scroll as u64);
        let status = format!(
            "{} · {p}/{} B · {} {n} · {}% · [{}]{}{}",
            self.title,
            self.total,
            l.tr("Ln", "Стр."),
            p.saturating_mul(100) / self.total.max(1),
            if self.hex_mode {
                l.tr("HEX", "БИНАРНЫЙ")
            } else {
                l.tr("TEXT", "ТЕКСТ")
            },
            if self.wrap {
                l.tr(" WRAP", " ПЕРЕНОС")
            } else {
                ""
            },
            if self.lines {
                l.tr(" LN", " СТРОКИ")
            } else {
                ""
            }
        );
        b.set_stringn(
            a.x,
            a.y,
            wrap::display(self.blame_status(l).unwrap_or(&status), t.tier()),
            a.width as usize,
            t.context_primary(),
        );
        if self.blame_enabled {
            self.blame_area.set(a);
            self.paint_blame_body(a, b, t);
        } else {
            let text = self
                .line_starts
                .get(self.scroll as usize)
                .map_or("", |&start| &self.text[start..]);
            let rows = text
                .lines()
                .take(a.height as usize)
                .enumerate()
                .map(|(i, s)| {
                    let mut spans = Vec::new();
                    if self.lines {
                        spans.push(Span::styled(
                            format!("{:6} ", n + i as u64),
                            t.editor_gutter(),
                        ));
                    }
                    let mut start = 0;
                    if !self.query.is_empty() {
                        for (j, m) in s.match_indices(&self.query) {
                            spans.push(Span::raw(&s[start..j]));
                            spans.push(Span::styled(m, t.selection()));
                            start = j + m.len();
                        }
                    }
                    spans.push(Span::raw(&s[start..]));
                    Line::from(spans)
                })
                .collect::<Vec<_>>();
            let mut body = Paragraph::new(rows).style(t.panel());
            if self.wrap {
                body = body.wrap(Wrap { trim: false });
            }
            body.render(Rect::new(a.x, a.y + 1, a.width, a.height - 2), b);
        }
        if let Some((goto, text)) = &self.prompt {
            let title = if *goto {
                l.tr("Goto line/0x", "Перейти к строке/0x")
            } else {
                l.tr("Search", "Поиск")
            };
            let mut m = dialog::spec(ModalKind::Form, title);
            let value = sanitize(text);
            m.blocks
                .push(ModalBlock::Fields(vec![dialog::field(title, &value, true)]));
            dialog::paint(
                a,
                b,
                t,
                h,
                m,
                &[],
                &[
                    (K::Enter, "Enter", l.tr("Apply", "Применить")),
                    (K::Esc, "Esc", l.tr("Cancel", "Отмена")),
                ],
            );
        } else {
            let row = owner_hints.unwrap_or(Rect::new(a.x, a.bottom() - 1, a.width, 1));
            let actions = [
                (2, "wrap", l.tr("Wrap", "Перенос")),
                (4, "hex", l.tr("Hex", "Двоичный")),
                (5, "goto", l.tr("Goto", "Перейти")),
                (7, "find", l.tr("Search", "Поиск")),
                (8, "lines", l.tr("Lines", "Строки")),
                (10, "close", l.tr("Close", "Закрыть")),
            ];
            let slots = actions.map(|(n, id, label)| {
                (
                    keys.label("vibe.files.viewer", id, &format!("F{n}")),
                    label,
                    label,
                )
            });
            for item in McKeyBar::paint(row, &slots, t, b) {
                h.push(
                    Rect::new(item.x, row.y, item.width, 1),
                    HitTarget::Pane(actions[item.original_index].0),
                );
            }
        }
    }
}
pub(super) fn bar<const N: usize>(
    a: Rect,
    b: &mut Buffer,
    t: &Theme,
    h: &mut HitMap,
    l: UiLang,
    keys: [(&str, &str); N],
) {
    let labels = keys.map(|(n, _)| format!("F{n}"));
    let mut items: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, (_, label))| HintEntry {
            key: &labels[i],
            label,
            priority: i as u8,
            is_help: false,
        })
        .collect();
    items.push(HintEntry {
        key: "?",
        label: l.tr("Help", "Справка"),
        priority: 0,
        is_help: true,
    });
    let y = a.bottom() - 1;
    for item in HintBar::paint(Rect::new(a.x, y, a.width, 1), &items, false, t, b) {
        h.push(
            Rect::new(item.x, y, item.width, 1),
            if item.original_index == N {
                HitTarget::Key(
                    K::Char('?'),
                    ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
                )
            } else {
                HitTarget::Pane(keys[item.original_index].0.parse().unwrap())
            },
        );
    }
}
