#![deny(unsafe_code)]
use crate::commands::tg_i18n::UiLang;
use std::ops::Range;
use vibe_registry::spot::markdown::{TelegramIssueKind, TelegramReport};
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ProblemSeverity {
    Error,
    Warning,
    Info,
    Spell,
}
#[derive(Clone, Debug)]
pub(crate) struct ProblemFix {
    pub title: String,
    pub replacement: String,
}
#[derive(Clone, Debug)]
pub(crate) struct ProblemEntry {
    pub severity: ProblemSeverity,
    pub message: String,
    /// Zero-based byte columns on the logical line.
    pub byte_range: Range<usize>,
    pub line: usize,
    pub source: &'static str,
    pub code: Option<String>,
    pub fixes: Vec<ProblemFix>,
}
#[derive(Default)]
pub(crate) struct ProblemBus(Vec<ProblemEntry>);
impl ProblemBus {
    pub fn clear_source(&mut self, source: &str) {
        self.0.retain(|e| e.source != source)
    }
    pub fn push(&mut self, entry: ProblemEntry) {
        self.0.push(entry)
    }
    pub fn entries(&self) -> &[ProblemEntry] {
        &self.0
    }
    fn count(&self, severity: ProblemSeverity) -> usize {
        self.0.iter().filter(|e| e.severity == severity).count()
    }
    pub fn error_count(&self) -> usize {
        self.count(ProblemSeverity::Error)
    }
    pub fn warning_count(&self) -> usize {
        self.count(ProblemSeverity::Warning)
    }
    pub fn spell_count(&self) -> usize {
        self.count(ProblemSeverity::Spell)
    }
    pub fn at_caret(&self, line: usize, byte_offset: usize) -> Option<&ProblemEntry> {
        self.0
            .iter()
            .filter(|e| {
                e.line == line
                    && (e.byte_range.contains(&byte_offset) || e.byte_range.start == byte_offset)
            })
            .min_by_key(|e| e.severity)
    }
    pub fn transient_banner(&self, line: usize, byte_offset: usize) -> Option<&ProblemEntry> {
        self.at_caret(line, byte_offset)
            .filter(|e| e.severity <= ProblemSeverity::Warning)
    }
    pub fn telegram(&mut self, report: &TelegramReport, l: UiLang) {
        use TelegramIssueKind::*;
        self.clear_source("telegram");
        for issue in &report.issues {
            let message = match issue.kind {
                InlineImage => l.tr(
                    "Attach a cover instead of an inline image.",
                    "Вместо изображения приложите обложку.",
                ),
                Table => l.tr(
                    "Tables are sent as plain text.",
                    "Таблица будет отправлена обычным текстом.",
                ),
                HorizontalRule => l.tr(
                    "Horizontal rules are sent as text.",
                    "Разделитель будет отправлен текстом.",
                ),
                HtmlTag => l.tr(
                    "HTML tags are not interpreted.",
                    "HTML-теги не интерпретируются.",
                ),
                HeadingFlattened => l.tr(
                    "Headings render as bold in Telegram.",
                    "Заголовок в Telegram станет полужирным.",
                ),
                UnsafeUrl => l.tr("Unsafe Telegram link.", "Небезопасная ссылка Telegram."),
                CaptionTooLong => l.tr(
                    "Shorten the caption to 1024 UTF-16 units.",
                    "Сократите подпись до 1024 единиц UTF-16.",
                ),
            };
            self.push(ProblemEntry {
                source: "telegram",
                line: issue.line.saturating_sub(1),
                byte_range: 0..usize::MAX,
                message: message.into(),
                severity: ProblemSeverity::Warning,
                code: Some(format!("{:?}", issue.kind)),
                fixes: vec![],
            });
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkKind {
    Problem(ProblemSeverity),
    Bookmark(Option<char>),
    Change(char),
}
impl MarkKind {
    pub fn sign(self) -> (char, bool) {
        use ProblemSeverity::*;
        match self {
            Self::Problem(s) => (
                match s {
                    Error => 'X',
                    Warning => '!',
                    Info => 'i',
                    Spell => '?',
                },
                false,
            ),
            Self::Bookmark(key) => (key.unwrap_or('@'), key.is_some()),
            Self::Change(c) => (c, false),
        }
    }
    pub fn priority(self) -> u8 {
        match self {
            Self::Problem(ProblemSeverity::Error) => 0,
            Self::Bookmark(_) => 1,
            Self::Change(_) => 2,
            Self::Problem(s) => 3 + s as u8,
        }
    }
}
#[test]
fn severity_and_ranges() {
    use ProblemSeverity::*;
    let mut bus = ProblemBus::default();
    for severity in [Spell, Info, Warning, Error] {
        bus.push(ProblemEntry {
            severity,
            message: String::new(),
            source: "test",
            line: 3,
            byte_range: 1..4,
            code: None,
            fixes: vec![],
        });
        assert_eq!(bus.at_caret(3, 1).unwrap().severity, severity);
        assert_eq!(bus.transient_banner(3, 2).is_some(), severity <= Warning);
        assert!(bus.at_caret(3, 4).is_none());
    }
    assert_eq!(
        (bus.error_count(), bus.warning_count(), bus.spell_count()),
        (1, 1, 1)
    );
    bus.clear_source("test");
    assert!(bus.entries().is_empty());
}

#[test]
fn telegram_replaces_only_its_own_warnings() {
    use vibe_registry::spot::markdown::telegram_diagnostics;
    let mut bus = ProblemBus::default();
    let report = telegram_diagnostics("# A heading");
    bus.telegram(&report, UiLang::En);
    bus.telegram(&report, UiLang::En);
    assert_eq!(bus.warning_count(), 1);
    assert!(bus.transient_banner(0, 5).is_some());
    bus.telegram(&telegram_diagnostics("plain"), UiLang::En);
    assert_eq!(bus.warning_count(), 0);
}
