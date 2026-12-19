#![deny(unsafe_code)]

use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

use super::command::EditorCommand;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct KeyStroke {
    pub(crate) code: KeyCode,
    pub(crate) modifiers: KeyModifiers,
}

impl KeyStroke {
    fn label(self) -> String {
        let mut label = String::new();
        for (flag, name) in [
            (KeyModifiers::CONTROL, "Ctrl+"),
            (KeyModifiers::ALT, "Alt+"),
            (KeyModifiers::SHIFT, "Shift+"),
            (KeyModifiers::SUPER, "Super+"),
            (KeyModifiers::HYPER, "Hyper+"),
            (KeyModifiers::META, "Meta+"),
        ] {
            if self.modifiers.contains(flag) {
                label.push_str(name);
            }
        }
        match self.code {
            KeyCode::Char(' ') => label.push_str("Space"),
            KeyCode::Char(ch) => label.push(ch.to_ascii_uppercase()),
            code => label.push_str(&code.to_string()),
        }
        label
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Keymap {
    // Keep insertion order so the first shortcut is stable for menu labels.
    bindings: Vec<(KeyStroke, EditorCommand)>,
}

impl Keymap {
    pub(crate) fn default_editor() -> Self {
        use EditorCommand as Cmd;
        use KeyCode::*;

        let ctrl = KeyModifiers::CONTROL;
        let shift = KeyModifiers::SHIFT;
        let alt = KeyModifiers::ALT;
        let plain = KeyModifiers::NONE;
        let bindings = [
            (plain, F(2), Cmd::Save),
            (ctrl, Char('s'), Cmd::Save),
            (ctrl, Char('z'), Cmd::Undo),
            (ctrl, Char('y'), Cmd::Redo),
            (ctrl | shift, Char('z'), Cmd::Redo),
            (ctrl, Char('c'), Cmd::Copy),
            (ctrl, Char('x'), Cmd::Cut),
            (ctrl, Char('v'), Cmd::Paste),
            (ctrl, Char('a'), Cmd::SelectAll),
            (plain, F(7), Cmd::Find),
            (ctrl, Char('f'), Cmd::Find),
            (ctrl, Char('r'), Cmd::Replace),
            (ctrl, Char('g'), Cmd::GotoLine),
            (alt, Char('e'), Cmd::LastEditLocation),
            (ctrl, Char('d'), Cmd::DuplicateLine),
            (ctrl | shift, Char('k'), Cmd::DeleteLine),
            (alt, Up, Cmd::MoveLineUp),
            (alt, Down, Cmd::MoveLineDown),
            (alt, Char('z'), Cmd::ToggleWrap),
            (alt, Char('v'), Cmd::ToggleMinimap),
            (alt, Char('8'), Cmd::ToggleSpecialChars),
            (shift, F(5), Cmd::ToggleWrap),
            (shift, F(8), Cmd::ToggleSpecialChars),
            (plain, Left, Cmd::MoveLeft),
            (plain, Right, Cmd::MoveRight),
            (plain, Up, Cmd::MoveUp),
            (plain, Down, Cmd::MoveDown),
            (ctrl, Left, Cmd::MoveWordLeft),
            (ctrl, Right, Cmd::MoveWordRight),
            (plain, Home, Cmd::MoveLineStart),
            (plain, End, Cmd::MoveLineEnd),
            (ctrl, Home, Cmd::MoveDocStart),
            (ctrl, End, Cmd::MoveDocEnd),
            (plain, PageUp, Cmd::PageUp),
            (plain, PageDown, Cmd::PageDown),
            (shift, Left, Cmd::SelectLeft),
            (shift, Right, Cmd::SelectRight),
            (shift, Up, Cmd::SelectUp),
            (shift, Down, Cmd::SelectDown),
            (shift, Home, Cmd::SelectLineStart),
            (shift, End, Cmd::SelectLineEnd),
            (plain, Enter, Cmd::InsertNewline),
            (plain, Tab, Cmd::InsertTab),
            (plain, Backspace, Cmd::Backspace),
            (plain, Delete, Cmd::Delete),
            (plain, Esc, Cmd::Close),
        ];
        Self {
            bindings: bindings
                .map(|(modifiers, code, cmd)| (KeyStroke { code, modifiers }, cmd))
                .into(),
        }
    }

    pub(crate) fn bindings(&self) -> impl Iterator<Item = (KeyStroke, EditorCommand)> + '_ {
        self.bindings.iter().copied()
    }

    pub(crate) fn resolve(&self, stroke: KeyStroke) -> Option<EditorCommand> {
        if let Some((_, cmd)) = self.bindings.iter().find(|(key, _)| *key == stroke) {
            return Some(*cmd);
        }
        match stroke.code {
            KeyCode::Char(ch)
                if !stroke
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                Some(EditorCommand::InsertChar(ch))
            }
            _ => None,
        }
    }

    pub(crate) fn bind(&mut self, stroke: KeyStroke, cmd: EditorCommand) {
        if let Some((_, current)) = self.bindings.iter_mut().find(|(key, _)| *key == stroke) {
            *current = cmd;
        } else {
            self.bindings.push((stroke, cmd));
        }
    }

    pub(crate) fn unbind(&mut self, stroke: KeyStroke) -> Option<EditorCommand> {
        let index = self.bindings.iter().position(|(key, _)| *key == stroke)?;
        Some(self.bindings.remove(index).1)
    }

    pub(crate) fn shortcut_label(&self, cmd: EditorCommand) -> Option<String> {
        self.bindings
            .iter()
            .find(|(_, bound)| *bound == cmd)
            .map(|(key, _)| key.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redo_label_tracks_first_remaining_binding() {
        let mut map = Keymap::default_editor();
        assert_eq!(
            map.shortcut_label(EditorCommand::Redo).as_deref(),
            Some("Ctrl+Y")
        );
        let key = KeyStroke {
            code: KeyCode::Char('y'),
            modifiers: KeyModifiers::CONTROL,
        };
        assert_eq!(map.unbind(key), Some(EditorCommand::Redo));
        assert_eq!(
            map.shortcut_label(EditorCommand::Redo).as_deref(),
            Some("Ctrl+Shift+Z")
        );
    }

    #[test]
    fn removing_rebound_character_restores_text_entry() {
        let mut map = Keymap::default_editor();
        let key = KeyStroke {
            code: KeyCode::Char('É'),
            modifiers: KeyModifiers::SHIFT,
        };
        map.bind(key, EditorCommand::Find);
        map.bind(key, EditorCommand::Replace);
        assert_eq!(map.resolve(key), Some(EditorCommand::Replace));
        assert_eq!(map.unbind(key), Some(EditorCommand::Replace));
        assert_eq!(map.resolve(key), Some(EditorCommand::InsertChar('É')));
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod input_tests;
