//! Footer hints are sourced from the same node-scoped routing contract as input.
use super::*;

pub(super) fn draw(state: &TgState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let [context, global] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
    Paragraph::new(Line::styled(state.context_help(lang), theme.key()))
        .wrap(Wrap { trim: true })
        .render(context, buf);
    Paragraph::new(Line::styled(state.global_help(lang), theme.key_desc())).render(global, buf);
}
