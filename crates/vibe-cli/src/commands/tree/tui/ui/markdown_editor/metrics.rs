#![deny(unsafe_code)]

use std::{collections::HashMap, ops::RangeInclusive};

use ropey::Rope;
use vibe_registry::spot::markdown::{TelegramReport, telegram_diagnostics};

use crate::commands::tree::tui::ui::editor::{EditDelta, TextDocument};

pub(crate) struct DocumentMetrics {
    word_count: usize,
    saved_len_chars: usize,
    saved_sha256: [u8; 32],
    telegram_cache: Option<(u64, TelegramReport, HashMap<usize, usize>)>,
    telegram_parses: usize,
}

impl DocumentMetrics {
    pub(crate) fn from_document(doc: &TextDocument, telegram_mode: bool) -> Self {
        let mut metrics = Self {
            word_count: Self::count_lines_words(doc.rope(), 0..=doc.len_lines() - 1),
            saved_len_chars: doc.len_chars(),
            saved_sha256: doc.sha256_digest(),
            telegram_cache: None,
            telegram_parses: 0,
        };
        if telegram_mode {
            metrics.ensure_telegram_report(doc);
        }
        metrics
    }

    pub(crate) fn count_lines_words(rope: &Rope, lines: RangeInclusive<usize>) -> usize {
        let start = *lines.start();
        if lines.is_empty() || start >= rope.len_lines() {
            return 0;
        }
        let end = lines.end().saturating_add(1).min(rope.len_lines());
        let mut count = 0;
        let mut in_word = false;
        // A word may span rope chunks, so carry its state across chunk boundaries.
        for ch in rope
            .slice(rope.line_to_char(start)..rope.line_to_char(end))
            .chars()
        {
            let word = !ch.is_whitespace();
            count += usize::from(word && !in_word);
            in_word = word;
        }
        count
    }

    pub(crate) fn apply_delta(
        &mut self,
        doc: &TextDocument,
        delta: EditDelta,
        old_range_words: usize,
    ) {
        let words = Self::count_lines_words(doc.rope(), delta.start_line..=delta.new_end_line);
        self.word_count = self.word_count - old_range_words + words;
        self.telegram_cache = None;
    }

    pub(crate) fn mark_saved(&mut self, doc: &TextDocument) {
        self.saved_len_chars = doc.len_chars();
        self.saved_sha256 = doc.sha256_digest();
    }

    pub(crate) fn word_count(&self) -> usize {
        self.word_count
    }

    pub(crate) fn char_count(&self, doc: &TextDocument) -> usize {
        doc.len_chars()
    }

    pub(crate) fn is_dirty(&self, doc: &TextDocument) -> bool {
        doc.dirty()
            && (doc.len_chars() != self.saved_len_chars || doc.sha256_digest() != self.saved_sha256)
    }

    pub(crate) fn ensure_telegram_report(&mut self, doc: &TextDocument) -> &TelegramReport {
        let version = doc.version();
        if self
            .telegram_cache
            .as_ref()
            .is_none_or(|cache| cache.0 != version)
        {
            let report = telegram_diagnostics(&doc.rope().to_string());
            let mut first_issue = HashMap::new();
            for (index, issue) in report.issues.iter().enumerate() {
                first_issue.entry(issue.line).or_insert(index);
            }
            self.telegram_parses += 1;
            self.telegram_cache = Some((version, report, first_issue));
        }
        &self.telegram_cache.as_ref().expect("report initialized").1
    }

    pub(crate) fn issue_index_on_line(&self, one_based_line: usize) -> Option<usize> {
        self.telegram_cache
            .as_ref()?
            .2
            .get(&one_based_line)
            .copied()
    }

    pub(crate) fn telegram_parse_count(&self) -> usize {
        self.telegram_parses
    }
}
