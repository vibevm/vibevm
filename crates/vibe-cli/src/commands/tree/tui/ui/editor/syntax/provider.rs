#![deny(unsafe_code)]

use super::{
    super::{DecorationKind, DecorationProvider, DecorationSpan, decorations::SYNTAX_PRIORITY},
    SyntaxCacheView,
};
use crate::commands::tree::tui::theme::Theme;
use ropey::Rope;
use smallvec::SmallVec;

pub(crate) struct SyntaxDecorationProvider(SyntaxCacheView, bool);
impl SyntaxDecorationProvider {
    pub(crate) fn for_page(mut self, page: bool) -> Self {
        self.1 = page;
        self
    }
    pub(crate) fn new(view: SyntaxCacheView) -> Self {
        Self(view, false)
    }
}
impl DecorationProvider for SyntaxDecorationProvider {
    fn decorate_line(
        &self,
        _: &Rope,
        line: usize,
        theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    ) {
        out.extend(self.0.runs(line).iter().map(|run| DecorationSpan {
            char_range: run.local_chars.clone(),
            kind: DecorationKind::Style(if self.1 {
                theme.page_syntax_style(run.token)
            } else {
                theme.syntax_style(run.token)
            }),
            priority: SYNTAX_PRIORITY,
            reveal_range: None,
            action: None,
            diagnostic: None,
        }));
    }
}
