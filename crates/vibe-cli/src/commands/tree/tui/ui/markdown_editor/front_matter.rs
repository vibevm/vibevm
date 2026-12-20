#![deny(unsafe_code)]
use super::MarkdownEditor;

pub(super) struct Properties {
    end: usize,
    keys: String,
}

impl MarkdownEditor {
    fn properties(&self) -> Option<&Properties> {
        self.properties
            .get_or_init(|| {
                if self.line_text(0) != "---" {
                    return None;
                }
                let mut keys = Vec::new();
                for i in 1..self.line_count() {
                    let line = self.line_text(i);
                    if matches!(line.as_str(), "---" | "...") {
                        return Some(Properties {
                            end: i,
                            keys: keys.join(", "),
                        });
                    }
                    if let Some((key, _)) = line.split_once(':')
                        && !key.is_empty()
                        && key
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
                    {
                        keys.push(key.to_owned());
                    }
                }
                None
            })
            .as_ref()
    }
    pub(crate) fn front_matter_end_line(&self) -> Option<usize> {
        self.properties().map(|p| p.end)
    }
    pub(super) fn properties_summary(&self, ascii: bool) -> String {
        let arrow = if ascii { ">" } else { "▸" };
        let label = self.lang.tr("Properties", "Свойства");
        match self.properties() {
            Some(p) if !p.keys.is_empty() => format!("{arrow} {label}: {}", p.keys),
            _ => format!("{arrow} {label}"),
        }
    }
}

#[test]
fn only_closed_leading_properties_with_top_level_keys() {
    use super::UiLang;
    for input in ["\n---\ntitle: x\n---", "---\ntitle: x"] {
        assert_eq!(
            MarkdownEditor::new(input, "", UiLang::En).front_matter_end_line(),
            None
        );
    }
    let e = MarkdownEditor::new(
        "---\ntitle: x\ntags:\n  nested: y\n...\ntext",
        "",
        UiLang::Ru,
    );
    assert_eq!(e.front_matter_end_line(), Some(4));
    assert_eq!(e.properties_summary(true), "> Свойства: title, tags");
}
