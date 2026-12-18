//! Contextual chips use the same selected-node routing contract as keyboard input.
use super::*;
use ratatui_crossterm::crossterm::event::KeyCode;

pub(super) fn draw_with_hits(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut ui::hit_map::HitMap,
) {
    let [context, global] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    // Each delimited chip wraps as a unit. Only complete labels are interactive.
    let mut x = context.x;
    let mut y = context.y;
    for (index, label) in state.context_help(lang).split(" · ").enumerate() {
        let key = keys(state).get(index).copied();
        let width = Line::raw(label).width().min(u16::MAX as usize) as u16;
        if x > context.x && x.saturating_add(width) > context.right() {
            x = context.x;
            y = y.saturating_add(1);
        }
        if y >= context.bottom() {
            break;
        }
        let available = context.right().saturating_sub(x);
        buf.set_stringn(
            x,
            y,
            label,
            usize::from(available),
            if key == Some(KeyCode::Enter) {
                theme.accent()
            } else {
                theme.key()
            },
        );
        if width <= available
            && let Some(key) = key
        {
            let mut add = |code, x, w| {
                if let Some(event) = state.chip_key(code) {
                    hits.push(
                        Rect::new(x, y, w, 1),
                        ui::hit_map::HitTarget::Key(event.code, event.modifiers),
                    );
                }
            };
            add(key, x, width);
            if key == KeyCode::Char('D') {
                let offset = Line::raw(state.shortcut("start", "D")).width() as u16 + 1;
                add(
                    KeyCode::Char('K'),
                    x + offset,
                    Line::raw(state.shortcut("stop", "K")).width() as u16,
                );
            }
        }
        x = x.saturating_add(width).saturating_add(3);
    }
    Paragraph::new(Line::styled(state.global_help(lang), theme.key_desc())).render(global, buf);
}

fn keys(state: &TgState) -> &'static [KeyCode] {
    match state.selected_node() {
        Some(NetworkNode::Provider(TransportKind::Torrent)) => &[
            KeyCode::Char('d'),
            KeyCode::Char('u'),
            KeyCode::Char('U'),
            KeyCode::Char('t'),
            KeyCode::Char(' '),
            KeyCode::Char('R'),
        ],
        Some(NetworkNode::TorrentItem(_)) => &[
            KeyCode::Char('p'),
            KeyCode::Char('s'),
            KeyCode::Char('x'),
            KeyCode::Char('R'),
        ],
        Some(NetworkNode::Provider(TransportKind::Telegram)) | None => &[
            KeyCode::Char('l'),
            KeyCode::Char('S'),
            KeyCode::Char('D'),
            KeyCode::Char('X'),
            KeyCode::Char('m'),
            KeyCode::Char('P'),
            KeyCode::Char('C'),
            KeyCode::Char('u'),
            KeyCode::F(2),
        ],
        Some(NetworkNode::TelegramAccount(_)) => &[
            KeyCode::Char('d'),
            KeyCode::Char('s'),
            KeyCode::Char('n'),
            KeyCode::Char('c'),
            KeyCode::Char('x'),
            KeyCode::Char('X'),
            KeyCode::Char(' '),
            KeyCode::F(2),
        ],
        Some(NetworkNode::SpotRepo(..)) => &[
            KeyCode::Enter,
            KeyCode::Char('s'),
            KeyCode::Char('b'),
            KeyCode::Char('t'),
            KeyCode::Char('i'),
            KeyCode::F(2),
        ],
        Some(NetworkNode::TelegramUnbound) => {
            &[KeyCode::Char('f'), KeyCode::Char(' '), KeyCode::F(2)]
        }
    }
}
