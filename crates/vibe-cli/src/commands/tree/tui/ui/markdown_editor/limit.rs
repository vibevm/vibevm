#![deny(unsafe_code)]
//! Advisory character-limit state for the status bar and embedders.
use super::{CharacterLimitStatus, MarkdownEditor};

impl MarkdownEditor {
    pub fn limit_status(&self) -> CharacterLimitStatus {
        let (count, limit) = if self.telegram_mode {
            let Some(report) = self.diagnostics.as_ref() else {
                return CharacterLimitStatus::Normal;
            };
            (report.rendered_utf16, report.limit_utf16)
        } else if let Some(limit) = self.char_limit {
            (self.char_count(), limit)
        } else {
            return CharacterLimitStatus::Normal;
        };
        if count > limit {
            CharacterLimitStatus::Exceeded
        } else if if self.telegram_mode {
            count >= 870
        } else {
            (count as u128) * 100 >= (limit as u128) * 85
        } {
            CharacterLimitStatus::Warning
        } else {
            CharacterLimitStatus::Normal
        }
    }
}
