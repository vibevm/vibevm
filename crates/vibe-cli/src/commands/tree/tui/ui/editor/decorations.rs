#![deny(unsafe_code)]
//! Line-local decorations. All offsets count Unicode scalar values, not bytes.

use std::ops::Range;

pub(crate) const SYNTAX_PRIORITY: u8 = 20;
pub(crate) const DIALECT_PRIORITY: u8 = 40;
pub(crate) const INTERACTIVE_PRIORITY: u8 = 100;

use ratatui_core::style::Style;
use ropey::Rope;
use smallvec::SmallVec;

use crate::commands::tree::tui::theme::Theme;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DecorationKind {
    Style(Style),
    Conceal,
    Replace { text: String, style: Style },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DecorationAction {
    Jump { target: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RevealPolicy {
    Cursor,
    AlwaysRevealed,
    NeverReveal,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DecorationSpan {
    pub(crate) char_range: Range<usize>,
    pub(crate) kind: DecorationKind,
    pub(crate) priority: u8,
    pub(crate) reveal_range: Option<Range<usize>>,
    pub(crate) action: Option<DecorationAction>,
    pub(crate) diagnostic: Option<DiagnosticSeverity>,
}

pub(crate) trait DecorationProvider: Send + Sync {
    fn decorate_line(
        &self,
        rope: &Rope,
        line: usize,
        theme: &Theme,
        out: &mut SmallVec<[DecorationSpan; 8]>,
    );
}

#[derive(Default)]
pub(crate) struct DecorationRegistry {
    providers: Vec<Box<dyn DecorationProvider>>,
}

impl DecorationRegistry {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn push(&mut self, provider: Box<dyn DecorationProvider>) {
        self.providers.push(provider);
    }

    pub(crate) fn clear(&mut self) {
        self.providers.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.providers.len()
    }

    pub(crate) fn collect_line(
        &self,
        rope: &Rope,
        line: usize,
        theme: &Theme,
    ) -> SmallVec<[DecorationSpan; 8]> {
        let mut spans = SmallVec::new();
        for provider in &self.providers {
            provider.decorate_line(rope, line, theme, &mut spans);
        }
        spans.sort_by_key(|s| (s.priority, s.char_range.start));
        spans
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecorationChannel {
    Background,
    Foreground,
    Underline,
    FontStyle,
    VirtualInsert,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DecorationLayer {
    Caret,
    Selection,
    ActiveMatch,
    Match,
    ReviewInsert,
    ReviewDelete,
    CaretLine,
    CodeOrQuoteTint,
    SectionTint,
    Problem,
    Spell,
    Link,
    Todo,
    SpecDialect,
    Syntax,
    FoldPlaceholder,
    NonPrintingMark,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct T0OverlaySignature {
    pub modifiers: ratatui_core::style::Modifier,
    pub insert: &'static str,
}
impl DecorationLayer {
    pub fn channels(&self) -> &'static [DecorationChannel] {
        use DecorationChannel::*;
        use DecorationLayer::*;
        match self {
            Caret => &[Background, Foreground, Underline, FontStyle, VirtualInsert],
            Selection | ActiveMatch | Match => &[Background, Foreground],
            ReviewInsert | CaretLine | CodeOrQuoteTint | SectionTint => &[Background],
            ReviewDelete => &[VirtualInsert, Foreground, FontStyle],
            Problem | Spell | Link => &[Underline],
            Todo | SpecDialect => &[Foreground],
            Syntax => &[Foreground, FontStyle],
            FoldPlaceholder | NonPrintingMark => &[VirtualInsert],
        }
    }
    pub fn default_priority(&self) -> u8 {
        use DecorationLayer::*;
        match self {
            Syntax => SYNTAX_PRIORITY,
            SpecDialect => DIALECT_PRIORITY,
            FoldPlaceholder => 10,
            NonPrintingMark => 0,
            _ => INTERACTIVE_PRIORITY - *self as u8,
        }
    }
    pub fn t0_signature(&self) -> T0OverlaySignature {
        use DecorationLayer::*;
        use ratatui_core::style::Modifier as M;
        let (modifiers, insert) = match self {
            Caret => (M::REVERSED | M::UNDERLINED, ""),
            Selection => (M::REVERSED, ""),
            ActiveMatch => (M::UNDERLINED | M::BOLD, ""),
            Match | Link => (M::UNDERLINED, ""),
            ReviewInsert => (M::empty(), "{+ +}"),
            ReviewDelete => (M::empty(), "[- -]"),
            FoldPlaceholder => (M::empty(), "..."),
            NonPrintingMark => (M::REVERSED, "$"),
            _ => (M::empty(), ""),
        };
        T0OverlaySignature { modifiers, insert }
    }
}
#[test]
fn distinct_overlay_signatures() {
    use DecorationLayer::*;
    let layers = [
        Caret,
        Selection,
        ActiveMatch,
        Match,
        ReviewInsert,
        ReviewDelete,
        FoldPlaceholder,
        NonPrintingMark,
    ];
    for (i, a) in layers.iter().enumerate() {
        for b in &layers[..i] {
            assert_ne!(a.t0_signature(), b.t0_signature(), "{a:?} {b:?}");
        }
    }
}
