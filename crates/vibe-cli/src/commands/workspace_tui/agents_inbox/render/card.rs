#![deny(unsafe_code)]
use super::*;
impl View<'_> {
    pub(super) fn card(&mut self, a: Rect, r: &Row, active: bool) {
        let t = self.t;
        let item = &r.item;
        let (glyph, color) = self.icon(item);
        draw_card_frame(a, color, active, t, self.b);
        let age = self.age(item.created_ms, r.asking());
        let x = a.width - 1 - age.width() as u16;
        let mut parts = vec![
            Span::styled(glyph, t.role_fg_bold(color)),
            Span::raw(" "),
            Span::styled(self.name(item), t.role_fg_bold(Role::Text)),
            Span::styled(
                self.safe(&format!(" · {}", label(r, self.l))),
                t.role_fg(Role::Subtext),
            ),
        ];
        if !item.read {
            parts.push(Span::styled(
                if self.ascii { " *" } else { " ●" },
                t.role_fg(Role::Iris),
            ));
        }
        self.b
            .set_line(a.x + 3, a.y, &parts.into(), x.saturating_sub(4));
        self.put(
            a,
            x,
            0,
            &age,
            t.role_fg(if active { Role::Text } else { Role::Subtext }),
        );
        let ink = match item.attention_state {
            State::Asking => Role::Gold,
            State::Failed => Role::Love,
            _ => Role::Subtext,
        };
        self.put(
            Rect {
                width: a.width - 1,
                ..a
            },
            5,
            1,
            &self
                .i
                .sent(&item.event_id, self.l)
                .unwrap_or_else(|| format_agent_detail(detail(r), self.l)),
            t.role_fg(ink),
        );
    }
}
