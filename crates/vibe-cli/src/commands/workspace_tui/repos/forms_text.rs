//! Single-line child editing shared by repository forms.
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A single-line edit is a child interaction: Esc restores its original value.
pub(in crate::commands::workspace_tui::repos) struct TextEdit {
    original: String,
    cursor: usize,
}

pub(in crate::commands::workspace_tui::repos) fn edit_text(
    value: &mut String,
    edit: &mut Option<TextEdit>,
    key: KeyEvent,
) -> bool {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    if edit.is_none() {
        if key.code == KeyCode::Enter
            || matches!(key.code, KeyCode::Char(c) if !c.is_control() && !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT))
        {
            *edit = Some(TextEdit {
                original: value.clone(),
                cursor: value.len(),
            });
            if key.code == KeyCode::Enter {
                return true;
            }
        } else {
            return false;
        }
    }
    let Some(state) = edit.as_mut() else {
        return false;
    };
    match key.code {
        KeyCode::Esc => {
            *value = state.original.clone();
            *edit = None;
        }
        KeyCode::Enter => *edit = None,
        KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
            *edit = None;
            return false;
        }
        KeyCode::Home => state.cursor = 0,
        KeyCode::End => state.cursor = value.len(),
        KeyCode::Char('a') if control => state.cursor = 0,
        KeyCode::Char('e') if control => state.cursor = value.len(),
        KeyCode::Char('u') if control => {
            value.drain(..state.cursor);
            state.cursor = 0;
        }
        KeyCode::Char('k') if control => value.truncate(state.cursor),
        KeyCode::Left => {
            state.cursor = value[..state.cursor]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
        }
        KeyCode::Right => {
            if let Some(c) = value[state.cursor..].chars().next() {
                state.cursor += c.len_utf8();
            }
        }
        KeyCode::Backspace => {
            if let Some((i, _)) = value[..state.cursor].char_indices().next_back() {
                value.drain(i..state.cursor);
                state.cursor = i;
            }
        }
        KeyCode::Delete => {
            if let Some(c) = value[state.cursor..].chars().next() {
                value.drain(state.cursor..state.cursor + c.len_utf8());
            }
        }
        KeyCode::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            value.insert(state.cursor, c);
            state.cursor += c.len_utf8();
        }
        _ => {}
    }
    true
}
