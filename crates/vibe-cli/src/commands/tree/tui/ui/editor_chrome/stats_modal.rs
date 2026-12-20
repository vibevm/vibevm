#![deny(unsafe_code)]
use super::super::system::modal::{
    Modal, ModalBlock, ModalButton, ModalKind, ModalLayout, ModalSpec,
};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(crate) struct DocumentStats {
    pub words: usize,
    pub chars_with_spaces: usize,
    pub chars_without_spaces: usize,
    pub paragraphs: usize,
    pub lines: usize,
    pub selected_words: Option<usize>,
    pub reading_minutes: usize,
}

impl DocumentStats {
    /// A paragraph is a run of nonblank lines. Count visible graphemes, not
    /// CR/LF delimiters, so a change of EOL convention leaves both counts intact.
    #[cfg(test)]
    pub fn compute(text: &str, selection: Option<&str>) -> Self {
        let mut stats = Self::from_chunks([text]);
        stats.selected_words = selection.map(|s| s.unicode_words().count());
        stats
    }

    // A rope boundary may split a grapheme, word or CRLF. Carry only the
    // unfinished line between chunks and segment complete lines together.
    pub(crate) fn from_chunks<'a>(chunks: impl IntoIterator<Item = &'a str>) -> Self {
        let mut stats = Self::default();
        let mut in_paragraph = false;
        let mut count = |line: &str| {
            stats.words += line.unicode_words().count();
            stats.lines += 1;
            let nonblank = !line.trim().is_empty();
            stats.paragraphs += usize::from(nonblank && !in_paragraph);
            in_paragraph = nonblank;
            for ch in line.graphemes(true) {
                stats.chars_with_spaces += 1;
                stats.chars_without_spaces += usize::from(!ch.trim().is_empty());
            }
        };
        let mut pending = String::new();
        for chunk in chunks {
            for part in chunk.split_inclusive('\n') {
                pending.push_str(part);
                if let Some(line) = pending.strip_suffix('\n') {
                    count(line.strip_suffix('\r').unwrap_or(line));
                    pending.clear();
                }
            }
        }
        if !pending.is_empty() {
            count(&pending);
        }
        stats.reading_minutes = stats.words.div_ceil(200);
        stats
    }
}

pub(crate) struct StatsModal(pub DocumentStats);
impl StatsModal {
    pub fn draw(&self, area: Rect, lang: UiLang, theme: &Theme, buf: &mut Buffer) -> ModalLayout {
        self.draw_with_code_lines(area, lang, theme, buf, None)
    }
    pub(crate) fn draw_with_code_lines(
        &self,
        area: Rect,
        lang: UiLang,
        theme: &Theme,
        buf: &mut Buffer,
        code_lines: Option<usize>,
    ) -> ModalLayout {
        let s = self.0;
        let mut rows = vec![
            (lang.tr("Words", "Слов"), s.words.to_string()),
            (
                lang.tr("Characters with spaces", "Знаков с пробелами"),
                s.chars_with_spaces.to_string(),
            ),
            (
                lang.tr("Characters without spaces", "Знаков без пробелов"),
                s.chars_without_spaces.to_string(),
            ),
            (lang.tr("Paragraphs", "Абзацев"), s.paragraphs.to_string()),
            (lang.tr("Lines", "Строк"), s.lines.to_string()),
        ];
        if let Some(lines) = code_lines {
            rows.push((
                lang.tr("Code block lines", "Строк кода во врезках"),
                lines.to_string(),
            ));
        }
        if let Some(selected) = s.selected_words {
            rows.push((
                lang.tr("Selected words", "Слова в выделении"),
                selected.to_string(),
            ));
        }
        rows.push((
            lang.tr("Reading time", "Время чтения"),
            format!("{} {}", s.reading_minutes, lang.tr("min", "мин")),
        ));
        paint(
            area,
            lang,
            theme,
            buf,
            lang.tr("Statistics", "Статистика"),
            &rows,
        )
    }
}

pub(crate) struct FileInfoModal<'a> {
    pub path: &'a str,
    pub encoding: &'a str,
    pub eol: &'a str,
    pub byte_size: u64,
    pub lines: usize,
    pub words: usize,
}
impl FileInfoModal<'_> {
    pub fn draw(&self, area: Rect, lang: UiLang, theme: &Theme, buf: &mut Buffer) -> ModalLayout {
        let rows = [
            (lang.tr("Path", "Путь"), self.path.to_owned()),
            (lang.tr("Encoding", "Кодировка"), self.encoding.to_owned()),
            (lang.tr("Line endings", "Конец строки"), self.eol.to_owned()),
            (lang.tr("Bytes", "Байт"), self.byte_size.to_string()),
            (lang.tr("Lines", "Строк"), self.lines.to_string()),
            (lang.tr("Words", "Слов"), self.words.to_string()),
        ];
        paint(
            area,
            lang,
            theme,
            buf,
            lang.tr("File info", "Сведения"),
            &rows,
        )
    }
}

fn paint(
    area: Rect,
    lang: UiLang,
    theme: &Theme,
    buf: &mut Buffer,
    title: &str,
    rows: &[(&str, String)],
) -> ModalLayout {
    // M1's fixed key column truncates long localized labels. Use flowing
    // paragraphs so labels and long paths can use the entire body width.
    let lines: Vec<_> = rows
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect();
    let spec = ModalSpec {
        kind: ModalKind::Message,
        title,
        blocks: lines
            .iter()
            .map(|line| ModalBlock::Paragraph(line))
            .chain([ModalBlock::Paragraph(" ")])
            .collect(),
        buttons: vec![ModalButton {
            label: lang.tr("Done", "Готово"),
            destructive: false,
            enabled: true,
        }],
        focused_button: 0,
        max_width: 72,
        max_height: 16,
        hint_entries: vec![],
    };
    Modal::paint(area, &spec, theme, buf)
}

#[test]
fn chunk_boundaries_do_not_split_words_graphemes_or_crlf() {
    let text = "cafe\u{301} Привет\r\n\r\nlast word\n";
    let expected = DocumentStats::compute(text, None);
    assert_eq!(
        (expected.words, expected.lines, expected.paragraphs),
        (4, 3, 2)
    );
    for (i, _) in text.char_indices() {
        assert_eq!(
            DocumentStats::from_chunks([&text[..i], &text[i..]]),
            expected
        );
    }
}
