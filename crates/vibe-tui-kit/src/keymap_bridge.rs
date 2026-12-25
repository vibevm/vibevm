//! Physical command keys only. Pass original events to text editors.
use ratatui_crossterm::crossterm::event::{
    KeyCode as CtKeyCode, KeyEvent, KeyEventKind, KeyModifiers as CtKeyModifiers,
};
use vibe_actions::keymap::{Key, KeyCode, KeyModifiers};

/// Resolve a command once, ignoring auto-repeat and release.
pub fn event_to_key(ev: &KeyEvent) -> Option<Key> {
    if ev.kind != KeyEventKind::Press {
        return None;
    }
    event_to_key_with_repeat(ev)
}

/// Accept held keys as well as initial presses, never releases.
pub fn event_to_key_with_repeat(k: &KeyEvent) -> Option<Key> {
    if !matches!(k.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
        return None;
    }
    let mut mods = KeyModifiers::NONE;
    if k.modifiers.contains(CtKeyModifiers::SHIFT) {
        mods = mods.with_shift();
    }
    if k.modifiers.contains(CtKeyModifiers::CONTROL) {
        mods = mods.with_ctrl();
    }
    if k.modifiers.contains(CtKeyModifiers::ALT) {
        mods = mods.with_alt();
    }
    Some(
        Key::new(map_code(
            k.code,
            k.modifiers.contains(CtKeyModifiers::SHIFT),
        )?)
        .with_mods(mods),
    )
}

// Only translate command keys; editors receive the original event.
fn command_char(ch: char, shift: bool) -> char {
    const RU: &str = "йцукенгшщзфывапролдячсмитьхъжэбю";
    const EN: &[u8] = b"qwertyuiopasdfghjklzxcvbnm[];',.";
    if ch.is_ascii() {
        return ch;
    }
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    let Some(i) = RU.chars().position(|c| c == lower) else {
        return ch;
    };
    let latin = char::from(EN[i]);
    if shift {
        match latin {
            ',' => return '<',
            '.' => return '>',
            ';' => return ':',
            '\'' => return '"',
            '[' => return '{',
            ']' => return '}',
            _ => {}
        }
    }
    if ch.is_uppercase() {
        latin.to_ascii_uppercase()
    } else {
        latin
    }
}

/// Map a crossterm [`KeyCode`] to the `vibe_actions` equivalent. Returns `None`
/// for codes the keymap does not model (e.g. media keys).
fn map_code(code: CtKeyCode, shift: bool) -> Option<KeyCode> {
    Some(match code {
        CtKeyCode::Char(' ') => KeyCode::Space,
        CtKeyCode::Char(ch) => KeyCode::Char(command_char(ch, shift)),
        CtKeyCode::Enter => KeyCode::Enter,
        CtKeyCode::Tab => KeyCode::Tab,
        CtKeyCode::BackTab => KeyCode::BackTab,
        CtKeyCode::Esc => KeyCode::Esc,
        CtKeyCode::Backspace => KeyCode::Backspace,
        CtKeyCode::Delete => KeyCode::Delete,
        CtKeyCode::Insert => KeyCode::Insert,
        CtKeyCode::Home => KeyCode::Home,
        CtKeyCode::End => KeyCode::End,
        CtKeyCode::PageUp => KeyCode::PageUp,
        CtKeyCode::PageDown => KeyCode::PageDown,
        CtKeyCode::Up => KeyCode::Up,
        CtKeyCode::Down => KeyCode::Down,
        CtKeyCode::Left => KeyCode::Left,
        CtKeyCode::Right => KeyCode::Right,
        CtKeyCode::F(n) => KeyCode::F(n),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use CtKeyModifiers as C;
    use KeyModifiers as M;

    #[test]
    fn shifted_ru_punctuation_and_repeat() {
        for (ru, plain, shifted) in [
            ('Б', ',', '<'),
            ('Ю', '.', '>'),
            ('Ж', ';', ':'),
            ('Э', '\'', '"'),
            ('Х', '[', '{'),
            ('Ъ', ']', '}'),
        ] {
            for ch in ru.to_lowercase().chain([ru]) {
                for (mods, expected, mapped) in [
                    (C::SHIFT, shifted, M::SHIFT),
                    (C::ALT, plain, M::ALT),
                    (C::SHIFT | C::ALT, shifted, M::ALT.with_shift()),
                ] {
                    let ev = KeyEvent::new(CtKeyCode::Char(ch), mods);
                    assert_eq!(
                        event_to_key(&ev),
                        Some(Key::char(expected).with_mods(mapped))
                    );
                }
            }
        }
        let mut ev = KeyEvent::new(CtKeyCode::Right, C::SHIFT);
        let press = Some(Key::new(KeyCode::Right).with_mods(M::SHIFT));
        assert_eq!(event_to_key(&ev), press);
        ev.kind = KeyEventKind::Repeat;
        assert_eq!(event_to_key(&ev), None);
        assert_eq!(event_to_key_with_repeat(&ev), press);
        ev.kind = KeyEventKind::Release;
        assert_eq!(event_to_key(&ev), None);
        assert_eq!(event_to_key_with_repeat(&ev), None);
    }

    #[test]
    fn commands_preserve_letters_and_space() {
        for (ch, code) in [
            ('л', KeyCode::Char('k')),
            ('Я', KeyCode::Char('Z')),
            (' ', KeyCode::Space),
        ] {
            let ev = KeyEvent::new(CtKeyCode::Char(ch), C::CONTROL);
            assert_eq!(event_to_key(&ev), Some(Key::new(code).with_mods(M::CTRL)));
        }
    }
}
