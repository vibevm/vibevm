#![deny(unsafe_code)]
use super::*;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// One row per revision line, indexed by line number minus one. For local
/// changes `author` carries the localized state label instead of a name.
#[derive(Clone, Debug, Default)]
pub(crate) struct BlameGutterRow {
    pub date: String,
    pub author: String,
    pub oid: Option<String>,
    pub summary: Option<String>,
    pub age_bucket: u8,
    pub uncommitted: bool,
    pub latest: bool,
}

impl BlameGutterRow {
    pub(crate) fn style(&self, theme: &Theme) -> Style {
        if self.uncommitted {
            theme.blame_uncommitted_style(theme.canvas())
        } else {
            theme.blame_age_style(self.age_bucket, theme.canvas())
        }
    }
}

pub(crate) fn format_blame_cell(row: &BlameGutterRow, width: u16, mono: bool) -> String {
    if width == 0 {
        return String::new();
    }
    if width == 1 {
        return match (mono, row.latest, row.uncommitted) {
            (_, true, _) => "*",
            (true, _, true) => "+",
            (true, _, _) => " ",
            _ => "▌",
        }
        .into();
    }
    let label = if row.uncommitted {
        match row.author.as_str() {
            "" | "вы, не в коммите" if width < 16 => "вы",
            "you, uncommitted" if width < 16 => "you",
            "" => "вы, не в коммите",
            label => label,
        }
        .to_owned()
    } else if width >= 20 {
        format!(
            "{} {}",
            row.date,
            row.author
                .split_whitespace()
                .next_back()
                .unwrap_or_default()
        )
    } else {
        row.date.clone()
    };
    let star = row.latest && !row.uncommitted;
    let mut left = usize::from(width) - usize::from(star) * 2;
    let mut result = String::new();
    for g in label.graphemes(true) {
        if g.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }) {
            continue;
        }
        if g.width() > left {
            break;
        }
        left -= g.width();
        result.push_str(g);
    }
    result.extend(std::iter::repeat_n(' ', left));
    if star {
        result.push_str(" *");
    }
    result
}

impl DiffViewState {
    pub(crate) fn toggle_blame(&mut self, lang: UiLang) {
        self.blame_enabled = !self.blame_enabled;
        self.update_blame_notice(lang);
    }
    pub(super) fn update_blame_notice(&mut self, lang: UiLang) {
        let hidden = self.blame_enabled && self.layout == DiffLayout::SideBySideCompact;
        if hidden != self.blame_hidden {
            self.blame_hidden = hidden;
            self.blame_notice = hidden.then(|| lang.tr("Side-by-side blame needs 116+ cols — switch to Unified", "Авторство в двух колонках доступно от 116 столбцов — переключитесь в единый вид").to_owned());
        }
    }
    pub(super) fn blame_slot(&self, checks: u16) -> Rect {
        if !self.blame_enabled {
            return Rect::default();
        }
        let width = self.layout.blame_width(self.area.width, checks);
        if width == 0 {
            return Rect::default();
        }
        let offset = if self.layout.split() && !self.blame_side_is_old {
            self.layout.code_each(self.area.width - checks - width - 1) + 7
        } else {
            0
        };
        Rect::new(
            self.area.x + checks + offset,
            self.area.y,
            width,
            self.area.height,
        )
    }
    pub(crate) fn blame_at(&self, index: usize) -> Option<&BlameGutterRow> {
        let DiffRow::CodePair {
            old_idx, new_idx, ..
        } = *self.projection.rows.get(index)?
        else {
            return None;
        };
        let doc = self.document()?;
        let number = if self.blame_side_is_old {
            doc.old.get(old_idx?)?.number
        } else {
            doc.new.get(new_idx?)?.number
        };
        self.blame_rows.get(number.checked_sub(1)?)?.as_ref()
    }
    pub(crate) fn blame_hit(&self, x: u16, y: u16) -> Option<&BlameGutterRow> {
        let checks = self
            .overlay
            .as_ref()
            .is_some_and(|o| o.hunks.values().any(|h| h.expanded));
        let slot = self.blame_slot(if checks { 4 } else { 0 });
        if !slot.contains((x, y).into()) {
            return None;
        }
        self.blame_at(self.scroll + usize::from(y - self.area.y))
    }
}
