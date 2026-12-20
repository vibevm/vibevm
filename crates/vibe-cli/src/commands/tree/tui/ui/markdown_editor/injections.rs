#![deny(unsafe_code)]
use super::super::editor_chrome::{
    contribution::{RulerMarker, RulerMarkerKind},
    injection::{InjectionRegion, injection_at},
    stats_modal::DocumentStats,
};
use super::{MarkdownEditor, PreviewMode};
use crate::commands::tree::tui::theme::Tier;

pub(super) struct Cache {
    regions: Vec<InjectionRegion>,
    prose: std::cell::OnceCell<usize>,
}

fn language(info: Option<&str>) -> String {
    match info.unwrap_or_default().to_ascii_lowercase().as_str() {
        "rust" | "rs" => "Rust",
        "toml" => "TOML",
        "xml" | "svg" => "XML",
        "json" => "JSON",
        "yml" | "yaml" => "YAML",
        "py" | "python" => "Python",
        "js" | "javascript" => "JavaScript",
        "ts" | "typescript" => "TypeScript",
        "tsx" => "TSX",
        "html" => "HTML",
        "css" => "CSS",
        "sql" => "SQL",
        "sh" | "shell" | "zsh" | "bash" => "Shell",
        "c" => "C",
        "c++" | "cpp" | "cc" | "cxx" => "C++",
        "go" | "golang" => "Go",
        "java" => "Java",
        "kt" | "kotlin" => "Kotlin",
        "dockerfile" | "docker" | "containerfile" => "Dockerfile",
        "diff" | "patch" => "Diff",
        _ => "Plain",
    }
    .into()
}

impl MarkdownEditor {
    fn cached_injections(&self) -> &Cache {
        self.injection_cache.get_or_init(|| {
            let rope = self.doc.rope();
            let front = self.front_matter_end_line();
            let regions = self
                .fences
                .spans(self.line_count())
                .filter(|(start, _)| front.is_none_or(|n| *start > n))
                .map(|(open, close)| {
                    let text = self.line_text(open);
                    let marker = text.trim_start();
                    let declared_lang = marker
                        .trim_start_matches(['`', '~'])
                        .split_whitespace()
                        .next()
                        .map(str::to_owned);
                    InjectionRegion {
                        language: language(declared_lang.as_deref()),
                        declared_lang,
                        lines: open + 1..close,
                        byte_range: rope.line_to_byte(open + 1)..rope.line_to_byte(close),
                        inner_indent: (text.len() - marker.len()) as u16,
                    }
                })
                .collect();
            Cache {
                regions,
                prose: Default::default(),
            }
        })
    }
    pub(crate) fn injections(&self) -> Vec<InjectionRegion> {
        self.cached_injections().regions.clone()
    }
    pub(crate) fn injection_at_caret(&self) -> Option<InjectionRegion> {
        injection_at(&self.cached_injections().regions, self.cursor_row, None).cloned()
    }
    pub(crate) fn active_injection_lang(&self) -> Option<String> {
        self.injection_at_caret().map(|r| r.language)
    }
    pub(crate) fn fenced_code_lines(&self) -> usize {
        self.cached_injections()
            .regions
            .iter()
            .map(|r| r.lines.len())
            .sum()
    }
    pub(crate) fn prose_word_count(&self) -> usize {
        let cache = self.cached_injections();
        *cache.prose.get_or_init(|| {
            use unicode_segmentation::UnicodeSegmentation;
            let start = self.front_matter_end_line().map_or(0, |end| end + 1);
            self.doc
                .rope()
                .lines()
                .enumerate()
                .skip(start)
                .filter(|(line, _)| self.fences.block(*line).is_none())
                .map(|(_, line)| std::borrow::Cow::from(line).unicode_words().count())
                .sum()
        })
    }
    pub(crate) fn apply_prose_stats(&self, stats: &mut DocumentStats) {
        stats.words = self.prose_word_count();
        stats.reading_minutes = stats.words.div_ceil(200);
    }
    pub(crate) fn injection_ruler_markers(&self) -> Option<Vec<RulerMarker>> {
        let region = self.injection_at_caret()?;
        if self.mode == PreviewMode::Reading {
            return Some(vec![]);
        }
        let step = match region.language.as_str() {
            "YAML" | "JSON" | "XML" | "HTML" | "JavaScript" | "TypeScript" => 2,
            _ => 4,
        };
        let pad = if self.mode == PreviewMode::Live {
            code_inset(self.viewport_width.tier.unwrap_or(Tier::T3))
        } else {
            0
        };
        let indent = indent_cells(&self.line_text(self.cursor_row)).min(u16::MAX as usize);
        Some(
            (1..=indent)
                .filter(|x| x % step == 0 || *x == indent)
                .map(|column| RulerMarker {
                    kind: RulerMarkerKind::Indent,
                    column: (column + pad).min(u16::MAX as usize) as u16,
                    action: None,
                })
                .collect(),
        )
    }
}

pub(super) fn code_inset(tier: Tier) -> usize {
    if matches!(tier, Tier::T0 | Tier::T1) {
        2
    } else {
        1
    }
}

pub(super) fn indent_cells(text: &str) -> usize {
    text.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .fold(0, |x, c| x + if c == '\t' { 4 - x % 4 } else { 1 })
}
