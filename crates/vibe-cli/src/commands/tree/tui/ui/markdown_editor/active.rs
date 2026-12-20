#![deny(unsafe_code)]
use super::{MarkdownEditor, body::tokens, section_ops::heading};

use super::MarkdownActiveFlags;

impl MarkdownEditor {
    pub(crate) fn active_formatting_flags(&self) -> MarkdownActiveFlags {
        let mut flags = MarkdownActiveFlags::default();
        if self.fences.block(self.cursor_row).is_some() {
            flags.code = true;
            return flags;
        }
        let line = self.line_text(self.cursor_row);
        let mut body = line.trim_start();
        if let Some(rest) = body.strip_prefix("**>").or_else(|| body.strip_prefix('>')) {
            flags.quote = true;
            body = rest.trim_start_matches(['>', '!', ' ']);
        }
        flags.heading_level = heading(if flags.quote { body } else { &line }).unwrap_or(0) as u8;
        if ["- ", "* ", "+ "].iter().any(|p| body.starts_with(p)) {
            body = &body[2..];
            flags.task_list = ["[ ] ", "[x] ", "[X] "].iter().any(|s| body.starts_with(s));
            flags.bullet_list = !flags.task_list;
        } else {
            let rest = body.trim_start_matches(|c: char| c.is_ascii_digit());
            flags.numbered_list =
                rest.len() < body.len() && (rest.starts_with(". ") || rest.starts_with(") "));
        }
        if let Some(at) =
            tokens::byte_at(&line, self.cursor_col).checked_sub(line.len() - body.len())
        {
            flags.inline(body, at);
        }
        flags
    }
}
impl MarkdownActiveFlags {
    fn inline(&mut self, mut text: &str, mut at: usize) {
        while !text.is_empty() {
            let skip = if let Some(ch) = text
                .strip_prefix('\\')
                .and_then(|s| s.chars().next())
                .filter(char::is_ascii_punctuation)
            {
                1 + ch.len_utf8()
            } else if text.starts_with('[')
                && let Some((label, close)) = tokens::link_ends(text)
            {
                if (1..=label).contains(&at) {
                    text = &text[1..label];
                    at -= 1;
                    continue;
                }
                close + 1
            } else if let Some((d, n)) = tokens::inline_pair(text) {
                let end = d.len() + n;
                if (d.len()..=end).contains(&at) {
                    match d {
                        "**" => self.bold = true,
                        "*" | "_" => self.italic = true,
                        "__" => self.underline = true,
                        "~~" => self.strike = true,
                        "||" => self.spoiler = true,
                        _ => {
                            self.code = true;
                            return;
                        }
                    }
                    text = &text[d.len()..end];
                    at -= d.len();
                    continue;
                }
                end + d.len()
            } else {
                text.chars().next().unwrap().len_utf8()
            };
            if skip > at {
                break;
            }
            text = &text[skip..];
            at -= skip;
        }
    }
}
