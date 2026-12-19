#![deny(unsafe_code)]
//! The crossterm → `vibe_actions::Key` bridge (PROP-037 §13.3 `#as-keymap`).
//!
//! The keymap resolver in `vibe_actions::keymap` is pure and terminal-agnostic
//! — it never touches `crossterm`. This module is the thin surface adapter that
//! converts a `crossterm::event::KeyEvent` into a `vibe_actions::Key` so the
//! input handler can drive `Keymap::resolve`. The `#no-render-dep` invariant
//! (PROP-039 §1) stays intact: the bridge lives in the TUI surface, never in
//! the `vibe_actions` crate.
//!
//! Drop rules (§13.3):
//! - non-`Press` events (Release/Repeat) → `None`;
//! - unsupported codes (media keys, etc.) → `None`.
//!
//! Crossterm sends the spacebar as `Char(' ')`, which is mapped to
//! `KeyCode::Space` so it matches the keymap's `"Space"` binding.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#action-catalogue");

use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as CtKeyCode, KeyEvent, KeyEventKind, KeyModifiers as CtKeyModifiers,
};
use vibe_actions::keymap::{Key, KeyCode, KeyModifiers};

/// Convert a crossterm [`Event`] into a `vibe_actions` [`Key`], or `None` if the
/// event is not a key press the keymap should see.
///
/// `pub(crate)` so the `vibe prefs` TUI (PROP-041 §8 `#commands-are-actions`)
/// can drive the same keymap resolver over the same crossterm events without
/// duplicating the bridge.
pub(crate) fn event_to_key(event: &Event) -> Option<Key> {
    let Event::Key(k) = event else {
        return None;
    };
    if k.kind != KeyEventKind::Press {
        return None;
    }
    key_event_to_key(k)
}

/// The inner conversion — assumes the event is already a Press.
fn key_event_to_key(k: &KeyEvent) -> Option<Key> {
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
    Some(Key::new(map_code(k.code)?).with_mods(mods))
}

// Only translate command keys; editors receive the original event.
fn command_char(ch: char) -> char {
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
    if ch.is_uppercase() {
        latin.to_ascii_uppercase()
    } else {
        latin
    }
}

/// Map a crossterm [`KeyCode`] to the `vibe_actions` equivalent. Returns `None`
/// for codes the keymap does not model (e.g. media keys).
fn map_code(code: CtKeyCode) -> Option<KeyCode> {
    Some(match code {
        CtKeyCode::Char(' ') => KeyCode::Space,
        CtKeyCode::Char(ch) => KeyCode::Char(command_char(ch)),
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
    #![allow(clippy::unwrap_used)]
    #[test]
    fn russian_alt_punctuation_uses_physical_keys() {
        for (ru, en) in "бюхъжэ".chars().zip(",.[];'".chars()) {
            for ch in [ru, ru.to_uppercase().next().unwrap()] {
                let event = Event::Key(ratatui_crossterm::crossterm::event::KeyEvent::new(
                    CtKeyCode::Char(ch),
                    CtKeyModifiers::ALT,
                ));
                assert_eq!(
                    event_to_key(&event),
                    Some(Key::char(en).with_mods(KeyModifiers::ALT))
                );
            }
        }
    }

    use super::*;

    fn press(code: CtKeyCode, mods: CtKeyModifiers) -> Event {
        Event::Key(KeyEvent::new(code, mods))
    }

    #[test]
    fn converts_f1_space_enter_shift_right_esc() {
        let k = event_to_key(&press(CtKeyCode::F(1), CtKeyModifiers::NONE));
        assert_eq!(k, Some(Key::new(KeyCode::F(1))));

        // Spacebar arrives as Char(' ') from crossterm.
        let k = event_to_key(&press(CtKeyCode::Char(' '), CtKeyModifiers::NONE));
        assert_eq!(k, Some(Key::new(KeyCode::Space)));

        let k = event_to_key(&press(CtKeyCode::Enter, CtKeyModifiers::NONE));
        assert_eq!(k, Some(Key::new(KeyCode::Enter)));

        let k = event_to_key(&press(CtKeyCode::Right, CtKeyModifiers::SHIFT));
        assert_eq!(
            k,
            Some(Key::new(KeyCode::Right).with_mods(KeyModifiers::SHIFT))
        );

        let k = event_to_key(&press(CtKeyCode::Esc, CtKeyModifiers::NONE));
        assert_eq!(k, Some(Key::new(KeyCode::Esc)));
    }

    #[test]
    fn drops_release_and_repeat_events() {
        // A Release event is dropped.
        let release = Event::Key(KeyEvent {
            code: CtKeyCode::Enter,
            modifiers: CtKeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: ratatui_crossterm::crossterm::event::KeyEventState::NONE,
        });
        assert_eq!(event_to_key(&release), None);

        let mut repeat = release;
        if let Event::Key(k) = &mut repeat {
            k.kind = KeyEventKind::Repeat;
        }
        assert_eq!(event_to_key(&repeat), None);
    }

    #[test]
    fn preserves_command_modifiers_and_physical_letters() {
        use CtKeyModifiers as C;
        use KeyModifiers as M;
        for (c, mods, expected, mapped) in [
            ('k', C::CONTROL, 'k', M::CTRL),
            ('K', C::CONTROL | C::SHIFT, 'K', M::CTRL.with_shift()),
            ('Z', C::ALT | C::SHIFT, 'Z', M::ALT.with_shift()),
            ('л', C::CONTROL, 'k', M::CTRL),
            ('Я', C::ALT | C::SHIFT, 'Z', M::ALT.with_shift()),
        ] {
            assert_eq!(
                event_to_key(&press(CtKeyCode::Char(c), mods)),
                Some(Key::new(KeyCode::Char(expected)).with_mods(mapped))
            );
        }
        assert_eq!(
            event_to_key(&press(CtKeyCode::F(3), C::SHIFT)),
            Some(Key::new(KeyCode::F(3)).with_mods(M::SHIFT))
        );
    }

    #[test]
    fn drops_non_key_events() {
        assert_eq!(
            event_to_key(&Event::FocusGained),
            None,
            "FocusGained is not a key"
        );
    }
}
