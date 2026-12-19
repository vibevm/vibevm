#![deny(unsafe_code)]
use super::super::{Event, file_edit_session::SessionEditor};
use super::*;
use crate::commands::tree::tui::ui::EditorOutcome;
impl SessionEditor {
    pub(in super::super) fn is_dirty(&self) -> bool {
        match self {
            Self::Source(e) => e.is_dirty(),
            Self::Markdown(e) => e.is_dirty(),
        }
    }
    pub(in super::super) fn take_osc52_sequence(&mut self) -> Option<String> {
        match self {
            Self::Source(e) => e.take_osc52_sequence(),
            Self::Markdown(e) => e.take_osc52_sequence(),
        }
    }
    pub(in super::super) fn revision(&self) -> u64 {
        match self {
            Self::Source(e) => e.revision(),
            Self::Markdown(e) => e.revision(),
        }
    }
    pub(in super::super) fn restore_position(&mut self, pos: EditorPosition) {
        match self {
            Self::Source(e) => e.restore_position(pos),
            Self::Markdown(e) => e.restore_position(pos),
        }
    }
    pub(in super::super) fn take_nav_checkpoint(&mut self) -> Option<EditorPosition> {
        match self {
            Self::Source(e) => e.take_nav_checkpoint(),
            Self::Markdown(e) => e.take_nav_checkpoint(),
        }
    }
    pub(in super::super) fn input(
        &mut self,
        event: &Event,
        theme: &Theme,
        map: &vibe_actions::Keymap,
    ) -> SourceEditorOutcome {
        match self {
            Self::Source(e) => match event {
                Event::Key(k) => e.handle_mapped_key(*k, Some(map)),
                Event::Mouse(m) => e.handle_mouse(*m, theme),
                Event::Paste(text) => {
                    e.handle_paste(text);
                    Keep
                }
                _ => Keep,
            },
            Self::Markdown(e) => {
                let outcome = match event {
                    Event::Key(k) => {
                        let result = e.handle_key(*k);
                        if std::mem::take(&mut e.zen_requested) {
                            return ToggleZen;
                        }
                        result
                    }
                    Event::Mouse(m) => e.handle_mouse(*m),
                    Event::Paste(text) => {
                        e.handle_paste(text);
                        return Keep;
                    }
                    _ => return Keep,
                };
                match outcome {
                    EditorOutcome::Accept(_) => Save,
                    EditorOutcome::Cancel => Cancel,
                    EditorOutcome::PromptDiscard => PromptDiscard,
                    EditorOutcome::NavigateBack => NavigateBack,
                    EditorOutcome::NavigateForward => NavigateForward,
                    EditorOutcome::NavigateLastEdit => NavigateLastEdit,
                    EditorOutcome::Keep => Keep,
                }
            }
        }
    }
}
