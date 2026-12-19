#![deny(unsafe_code)]
use super::*;

impl SourceEditor {
    /// Accept qualified catalog IDs and the local names used by ribbon contributions.
    pub(in super::super) fn execute_action(&mut self, action_id: &str) -> bool {
        use EditorCommand::*;
        let name = match action_id.split_once('/') {
            Some(("vibe.editor", name)) => name,
            Some(("vibe.editor.shell", name @ ("toggle.wrap" | "toggle.marks"))) => name,
            Some(_) => return false,
            None => action_id,
        };
        let command = match name {
            "toggle.line.numbers" => {
                if !self.zen {
                    self.show_line_numbers = !self.show_line_numbers;
                    let ([_, right, status], ..) = self.widget.display_state();
                    self.widget
                        .set_chrome(self.show_line_numbers, right, status);
                }
                return true;
            }
            "syntax.language" => {
                self.overlay = Some(SourceOverlay::LanguagePicker { selected: 0 });
                return true;
            }
            "back" | "forward" | "last.edit.location" => {
                self.pending_navigation = Some(match name {
                    "back" => NavigateBack,
                    "forward" => NavigateForward,
                    _ => NavigateLastEdit,
                });
                return true;
            }
            "toggle.minimap" if self.zen => return true,
            "toggle.minimap" => ToggleMinimap,
            "toggle.wrap" => ToggleWrap,
            "toggle.marks" => ToggleSpecialChars,
            "select.all" => SelectAll,
            "duplicate.line" => DuplicateLine,
            "delete.line" => DeleteLine,
            "move.line.up" => MoveLineUp,
            "move.line.down" => MoveLineDown,
            "undo" => Undo,
            "redo" => Redo,
            "cut" => Cut,
            "copy" => Copy,
            "paste" => Paste,
            "find" => Find,
            "replace" => Replace,
            "goto.line" => GotoLine,
            _ => return false,
        };
        let version = self.document().version();
        let action = self.widget.execute(command);
        self.finish_command(version, action);
        true
    }

    /// Navigation stacks belong to the enclosing file session, just as for keys.
    pub(in super::super) fn take_navigation_request(&mut self) -> Option<SourceEditorOutcome> {
        self.pending_navigation.take()
    }
}
