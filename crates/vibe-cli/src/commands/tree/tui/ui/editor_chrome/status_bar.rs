#![deny(unsafe_code)]
use super::{
    contribution::{EditorShellContribution, StatusSegment, drop_rank as rank, status_id},
    glyphs::ChromeGlyphs,
    marks::{Mark, describe_char_for_status},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::page_prefs::StatusBarMode,
        theme::{Theme, Tier},
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusClickTarget {
    FlagsMenu,
    GotoLine,
    Stats,
    CycleMode,
    SelectMode(usize),
    WidthMinus,
    WidthPlus,
    WidthSlider,
    CustomAction(&'static str),
}
use StatusClickTarget as Target;

#[derive(Default, Debug)]
pub(crate) struct StatusHitPlan {
    pub hits: Vec<(Rect, Target)>,
}
impl StatusHitPlan {
    pub fn hit_test(&self, x: u16, y: u16) -> Option<Target> {
        self.hits
            .iter()
            .find(|(rect, _)| rect.contains((x, y).into()))
            .map(|(_, target)| *target)
    }
}

/// One-based position and optional (current, total) heading from the editor's
/// cached outline. Notices are supplied only for the event that raised them.
pub(crate) struct StatusBar<'a> {
    pub read_only: bool,
    pub file_name: Option<String>,
    pub dirty: bool,
    pub ribbon_hidden: bool,
    pub mode: StatusBarMode,
    pub lang: UiLang,
    pub glyphs: ChromeGlyphs,
    pub line: usize,
    pub column: usize,
    pub heading: Option<(usize, usize)>,
    pub words: usize,
    pub selected_words: Option<usize>,
    /// UTF-16 units, limit and unsupported items.
    pub telegram: Option<(usize, usize, usize)>,
    pub encoding: &'a str,
    pub eol: &'a str,
    pub show_all: bool,
    pub no_wrap: bool,
    pub unlocked: bool,
    pub width: u16,
    pub effective_width: u16,
    pub chrome_hint: Option<&'a str>,
    pub transient_notice: Option<&'a str>,
    pub char_under_caret: Option<char>,
}

struct Part {
    active: bool,
    text: String,
    target: Option<Target>,
}
#[derive(Default)]
struct Run(Vec<Part>);
impl Run {
    fn add(&mut self, text: impl Into<String>, target: Option<Target>) {
        self.0.push(Part {
            active: false,
            text: text.into(),
            target,
        });
    }
    // Only the name may shrink: never clip the stage or a grapheme.
    fn fit_list(&mut self, budget: usize, combined: Option<&str>, sep: &str) {
        use unicode_segmentation::UnicodeSegmentation;
        let excess = self.width().saturating_sub(budget);
        if excess == 0 {
            return;
        }
        let Some(label) = combined else {
            return;
        };
        let Some((name, stage)) = label.rsplit_once(sep) else {
            return;
        };
        let Some(part) = self.0.iter_mut().find(|p| p.text == label) else {
            return;
        };
        let room = name.width().saturating_sub(excess);
        let mut prefix = String::new();
        for g in name.graphemes(true) {
            if prefix.width() + g.width() > room {
                break;
            }
            prefix.push_str(g);
        }
        part.text = if prefix.is_empty() {
            stage.into()
        } else {
            format!("{prefix}{sep}{stage}")
        };
    }
    fn width(&self) -> usize {
        self.0.iter().map(|p| p.text.width()).sum()
    }
    fn segment(&mut self, sep: &str, text: impl Into<String>, target: Option<Target>) {
        if !self.0.is_empty() {
            self.add(sep, None);
        }
        self.add(text, target);
    }
    fn paint(
        self,
        area: Rect,
        ink: Style,
        selected: Style,
        muted: Style,
        buf: &mut Buffer,
        plan: &mut StatusHitPlan,
    ) {
        let mut x = area.x;
        for Part {
            text,
            target,
            active,
        } in self.0
        {
            if text.width() > usize::from(area.right() - x) {
                break;
            }
            let (end, _) = buf.set_stringn(
                x,
                area.y,
                &text,
                usize::from(area.right() - x),
                if active {
                    selected
                } else if target.is_some() {
                    ink
                } else {
                    muted
                },
            );
            if let Some(target) = target.filter(|_| end > x) {
                plan.hits.push((Rect::new(x, area.y, end - x, 1), target));
            }
            x = end;
            if x >= area.right() {
                break;
            }
        }
    }
}

impl StatusBar<'_> {
    fn separator(&self) -> &'static str {
        if self.glyphs.ascii() { " | " } else { " · " }
    }
    // Reserve the dirty indicator and reading flag even during notices.
    fn prefix(&self, available: usize) -> String {
        use unicode_segmentation::UnicodeSegmentation;
        let dirty = self.ribbon_hidden && self.dirty;
        let mark = if self.glyphs.ascii() { "*" } else { "●" };
        let flag = if self.read_only {
            self.lang.tr("read-only", "только чтение")
        } else {
            ""
        };
        let mut prefix = String::new();
        if self.ribbon_hidden
            && let Some(name) = &self.file_name
        {
            let budget = available.saturating_sub(
                flag.width()
                    + usize::from(dirty) * 2
                    + usize::from(self.read_only) * 3
                    + 3
                    + (available / 2).min(24),
            );
            for ch in name.graphemes(true) {
                if prefix.width() + ch.width() > budget {
                    break;
                }
                prefix.push_str(ch);
            }
        }
        if dirty {
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str(mark);
        }
        if self.read_only {
            if !prefix.is_empty() {
                prefix.push_str(if prefix.width() + 3 + flag.width() <= available {
                    self.separator()
                } else {
                    " "
                });
            }
            prefix.push_str(flag);
        }
        if !prefix.is_empty() && prefix.width() + 3 <= available {
            prefix.push_str(self.separator());
        }
        prefix
    }
    fn message(&self, tier: Tier) -> Option<String> {
        if let Some(text) = self.chrome_hint.or(self.transient_notice) {
            return Some(text.into());
        }
        let ch = self.char_under_caret?;
        (tier == Tier::T0 && ch != ' ' && Mark::of(ch).is_some())
            .then(|| describe_char_for_status(ch, self.lang))
    }

    fn compact(&self, segments: &[StatusSegment], prose: bool) -> Run {
        let mut out = Run::default();
        out.add(
            format!("{}:{}", self.line, self.column),
            Some(Target::GotoLine),
        );
        if prose {
            out.segment(
                "  ",
                self.selected_words
                    .map_or_else(|| self.words.to_string(), |n| format!("{n}/{}", self.words)),
                Some(Target::Stats),
            );
        }
        if let Some(s) = segments.iter().find(|s| s.id == status_id::LANGUAGE) {
            out.segment(
                "  ",
                s.compact.as_ref().unwrap_or(&s.label),
                s.action.map(Target::CustomAction),
            );
        }
        if let Some((units, limit, _)) = self.telegram {
            out.segment("  ", format!("{units}/{limit}"), None);
        }
        for s in segments
            .iter()
            .filter(|s| s.drop_rank == rank::NEVER && s.id != status_id::LANGUAGE)
        {
            out.segment(
                "  ",
                s.compact.as_ref().unwrap_or(&s.label),
                s.action.map(Target::CustomAction),
            );
        }
        let n = [self.show_all, self.no_wrap, self.unlocked]
            .into_iter()
            .filter(|v| *v)
            .count();
        if n > 0 {
            out.segment(
                "  ",
                format!(
                    "{} {n} {}",
                    self.lang.tr("flags", "флажки"),
                    self.glyphs.list
                ),
                Some(Target::FlagsMenu),
            );
        }
        out
    }
}

#[path = "status_draw.rs"]
mod draw;
pub(crate) use draw::draw_status_bar;
#[cfg(test)]
#[path = "status_tests.rs"]
mod status_tests;

#[path = "status_bar_segments.rs"]
mod segments;
