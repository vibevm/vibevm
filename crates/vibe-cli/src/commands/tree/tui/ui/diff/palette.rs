#![deny(unsafe_code)]
use super::*;

/// The sole adapter between diff layers and theme roles.
pub(super) struct DiffPalette<'a>(pub &'a Theme);
impl DiffPalette<'_> {
    pub fn mono(&self) -> bool {
        self.0.tier() == Tier::T0
    }
    pub fn sign(&self, kind: DiffKind) -> Style {
        let mut sign = match kind {
            DiffKind::Removed => self.0.diff_removed_sign(),
            DiffKind::Added => self.0.diff_added_sign(),
            DiffKind::Context => self.0.dim(),
            DiffKind::Modified => self.0.diff_modified_sign(),
            DiffKind::Conflict => self.0.diff_conflict_sign(),
        };
        // Inherit Base from the host panel, including unstyled terminal surfaces.
        sign.bg = None;
        sign
    }
    pub fn line(&self, kind: DiffKind) -> Style {
        self.0.text().bg(match kind {
            DiffKind::Context => return self.0.text(),
            DiffKind::Added => self.0.diff_added_bg(),
            DiffKind::Removed => self.0.diff_removed_bg(),
            DiffKind::Modified => self.0.diff_modified_bg(),
            DiffKind::Conflict => self.0.diff_conflict_bg(),
        })
    }
    pub fn word(&self, old: bool, kind: DiffKind) -> Style {
        if kind == DiffKind::Modified && self.0.tier() >= Tier::T2 {
            self.0.diff_word_modified()
        } else if old {
            self.0.diff_word_removed()
        } else {
            self.0.diff_word_added()
        }
    }
    pub fn syntax_style(&self, tok: SyntaxToken) -> Style {
        self.0.diff_syntax_style(tok)
    }
    pub fn header(&self) -> Style {
        self.0.diff_hunk_header()
    }
    pub fn fold(&self) -> Style {
        self.0.diff_fold()
    }
}
