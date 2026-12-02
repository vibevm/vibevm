//! Context supplied by an embedding screen; no workspace or transport state.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");
use crate::commands::tg_i18n::UiLang;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct MarkdownEditorConfig {
    pub title: String,
    pub lang: UiLang,
    pub telegram_mode: bool,
    pub base_dir: Option<PathBuf>,
    pub char_limit: Option<usize>,
}

impl MarkdownEditorConfig {
    pub fn telegram(title: impl Into<String>, lang: UiLang) -> Self {
        Self {
            title: title.into(),
            lang,
            telegram_mode: true,
            base_dir: None,
            char_limit: None,
        }
    }

    pub fn document(title: impl Into<String>, lang: UiLang) -> Self {
        Self {
            telegram_mode: false,
            ..Self::telegram(title, lang)
        }
    }

    #[must_use]
    pub fn with_base_dir(mut self, base_dir: impl Into<PathBuf>) -> Self {
        self.base_dir = Some(base_dir.into());
        self
    }
}
