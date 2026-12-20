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
        if self.glyphs.mono { " | " } else { " · " }
    }
    // Reserve the dirty indicator and reading flag even during notices.
    fn prefix(&self, available: usize) -> String {
        use unicode_segmentation::UnicodeSegmentation;
        let dirty = self.ribbon_hidden && self.dirty;
        let mark = if self.glyphs.mono { "*" } else { "●" };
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
                " ",
                self.selected_words
                    .map_or_else(|| self.words.to_string(), |n| format!("{n}/{}", self.words)),
                Some(Target::Stats),
            );
        }
        if let Some((units, limit, _)) = self.telegram {
            out.segment(" ", format!("{units}/{limit}"), None);
        }
        for s in segments.iter().filter(|s| s.drop_rank == rank::NEVER) {
            out.segment(
                " ",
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
                " ",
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
    fn left(
        &self,
        stage: Option<u8>,
        tight: bool,
        available: usize,
        prose: bool,
        segments: &[StatusSegment],
        heading: Option<(usize, usize)>,
    ) -> Run {
        let mut out = Run::default();
        let l = self.lang;
        let quiet = self.mode == StatusBarMode::Quiet;
        let sep = if tight { " " } else { self.separator() };
        if prose
            && !quiet
            && stage < Some(rank::PATH)
            && let Some((n, m)) = heading
            && m > 0
        {
            out.add(
                format!(
                    "{} {n} {} {m}",
                    l.tr("Heading", "Заголовок"),
                    l.tr("of", "из")
                ),
                None,
            );
        }
        let position = if quiet || stage >= Some(rank::POSITION) {
            format!("{}:{}", self.line, self.column)
        } else {
            format!(
                "{} {}, {} {}",
                l.tr("Line", "Строка"),
                self.line,
                l.tr("Col", "столбец"),
                self.column
            )
        };
        out.segment(sep, position, Some(Target::GotoLine));
        if prose {
            let selected = self
                .selected_words
                .map(|n| format!("{n} {} ", l.tr("of", "из")))
                .unwrap_or_default();
            out.segment(
                sep,
                format!("{}: {selected}{}", l.tr("Words", "Слов"), self.words),
                Some(Target::Stats),
            );
        }
        if !quiet {
            if let Some((units, limit, _)) = self.telegram {
                out.segment(
                    sep,
                    if tight {
                        format!("UTF-16:{units}/{limit}")
                    } else {
                        format!("UTF-16: {units} / {limit}")
                    },
                    None,
                );
            }
            if stage < Some(rank::ENCODING) {
                if let Some(language) = segments.iter().find(|s| s.id == status_id::LANGUAGE) {
                    out.segment(
                        sep,
                        &language.label,
                        language.action.map(Target::CustomAction),
                    );
                }
                out.segment(sep, format!("{}{sep}{}", self.encoding, self.eol), None);
                if let Some(indent) = segments.iter().find(|s| s.id == "indent") {
                    out.segment(
                        sep,
                        indent.label.to_lowercase(),
                        indent.action.map(Target::CustomAction),
                    );
                }
            }
        }
        let nowrap = l.tr("no wrap", "без переноса");
        let unlocked = l.tr("unlocked", "замок открыт");
        let marks = if self.glyphs.mono {
            l.tr("$ marks", "$ знаки").to_owned()
        } else {
            format!("{} {}", self.glyphs.paragraph, l.tr("all", "все"))
        };
        let flags = usize::from(self.show_all) * (marks.width() + 1)
            + usize::from(self.no_wrap) * (nowrap.width() + 1)
            + usize::from(self.unlocked) * (unlocked.width() + 1);
        let abbreviate = tight && out.width() + flags > available;
        if self.show_all {
            out.segment(sep, marks, None);
        }
        if self.no_wrap {
            out.segment(
                sep,
                if abbreviate {
                    l.tr("nowrap", "без пер.")
                } else {
                    nowrap
                },
                None,
            );
        }
        if self.unlocked {
            out.segment(
                sep,
                if abbreviate {
                    self.glyphs.unlocked
                } else {
                    unlocked
                },
                None,
            );
        }
        out
    }

    /// A Modes segment contains space-separated choices and the active label
    /// in compact. Other segments use their registry action and compact text.
    fn right(&self, stage: Option<u8>, segments: &[StatusSegment], short: bool) -> Run {
        let mut out = Run::default();
        let quiet = self.mode == StatusBarMode::Quiet;
        let g = self.glyphs;
        for s in segments {
            if !quiet
                && stage < Some(rank::ENCODING)
                && matches!(s.id, status_id::LANGUAGE | "indent")
            {
                continue;
            }
            let compact = quiet || stage >= Some(s.drop_rank);
            if s.id == "modes" {
                if compact {
                    if let Some(active) = &s.compact {
                        let label = if g.mono {
                            format!("[{active}]")
                        } else if quiet {
                            active.clone()
                        } else {
                            format!("{active} {}", g.list)
                        };
                        out.segment("  ", label, Some(Target::CycleMode));
                    }
                } else {
                    for (i, label) in s.label.split_whitespace().enumerate() {
                        let active = s.compact.as_deref() == Some(label);
                        let text = if active && g.mono {
                            format!("[{label}]")
                        } else {
                            label.to_owned()
                        };
                        out.segment(" ", text, Some(Target::SelectMode(i)));
                        out.0.last_mut().unwrap().active = active;
                    }
                }
            } else {
                let label = if compact {
                    s.compact
                        .as_ref()
                        .or_else(|| (s.drop_rank == rank::NEVER).then_some(&s.label))
                } else {
                    Some(&s.label)
                };
                if let Some(label) = label {
                    out.segment("  ", label, s.action.map(Target::CustomAction));
                }
            }
        }
        if !quiet {
            let mut width = format!("{} {}", self.lang.tr("width", "ширина"), self.width);
            if !short
                && (self.effective_width < self.width
                    || segments.iter().any(|s| {
                        s.id == "modes"
                            && s.compact.as_deref() == Some(self.lang.tr("Split", "Рядом"))
                    }))
            {
                width.push_str(&format!(
                    "{}{} {}",
                    self.separator(),
                    self.lang.tr("text", "текст"),
                    self.effective_width
                ));
            }
            // Locked arrows focus the control; only unlocked arrows change size.
            let arrow = |action| {
                Some(if self.unlocked {
                    action
                } else {
                    Target::WidthSlider
                })
            };
            out.segment("  ", g.left, arrow(Target::WidthMinus));
            out.add(" ", None);
            if stage.is_none() {
                let thumb = usize::from((self.width.clamp(40, 160) - 40 + 15) / 30);
                out.add(
                    format!(
                        "{}{}{}",
                        g.slider.repeat(thumb),
                        g.thumb,
                        g.slider.repeat(4 - thumb)
                    ),
                    Some(Target::WidthSlider),
                );
            } else {
                out.add(&width, Some(Target::WidthSlider));
            }
            out.add(" ", None);
            out.add(g.right, arrow(Target::WidthPlus));
            if stage.is_none() {
                out.add(" ", None);
                out.add(width, Some(Target::WidthSlider));
            }
        }
        out
    }
}

pub(crate) fn draw_status_bar(
    area: Rect,
    state: &StatusBar<'_>,
    contribution: &dyn EditorShellContribution,
    theme: &Theme,
    buf: &mut Buffer,
) -> StatusHitPlan {
    let mut plan = StatusHitPlan::default();
    let mut area = area.intersection(buf.area);
    if area.is_empty() {
        return plan;
    }
    area.height = 1;
    let (surface, muted) = match state.mode {
        StatusBarMode::Word => (
            theme.ribbon_band(),
            theme.chrome_muted_on(theme.ribbon_band()),
        ),
        StatusBarMode::Quiet => (theme.canvas(), theme.canvas_secondary_style()),
    };
    let ink = theme.editor_text_on(surface);
    let selected = match theme.tier() {
        Tier::T0 => ink,
        Tier::T1 => ink.add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        _ => theme.ribbon_active_tab_style(),
    };
    for x in area.x..area.right() {
        buf[(x, area.y)].reset();
        buf[(x, area.y)].set_style(surface);
    }
    let prefix = state.prefix(usize::from(area.width));
    let (start, _) = buf.set_stringn(area.x, area.y, prefix, usize::from(area.width), ink);
    area.width = area.right() - start;
    area.x = start;
    if area.is_empty() {
        return plan;
    }
    let available = usize::from(area.width);
    if let Some(message) = state.message(theme.tier()) {
        buf.set_stringn(area.x, area.y, message, available, ink);
        return plan;
    }
    let mut segments = contribution.status_segments();
    if let Some((_, _, count)) = state.telegram
        && count > 0
        && !segments.iter().any(|s| s.id == status_id::PROBLEMS)
    {
        segments.push(StatusSegment {
            id: status_id::PROBLEMS,
            label: format!("! {count}"),
            compact: Some(format!("!{count}")),
            drop_rank: rank::NEVER,
            action: None,
        });
    }
    let outline = contribution.outline();
    let heading = if outline.is_empty() {
        state.heading
    } else {
        super::contribution::heading_at(&outline, state.line.saturating_sub(1))
    };
    let mut ranks: Vec<_> = (rank::WIDTH..=rank::POSITION).collect();
    ranks.extend(
        segments
            .iter()
            .map(|s| s.drop_rank)
            .filter(|r| *r != rank::NEVER),
    );
    ranks.sort_unstable();
    ranks.dedup();
    for stage in std::iter::once(None).chain(ranks.iter().copied().map(Some)) {
        let mut right = state.right(stage, &segments, false);
        let gap = usize::from(!right.0.is_empty());
        let left_run = |tight| {
            state.left(
                stage,
                tight,
                available,
                contribution.prose(),
                &segments,
                heading,
            )
        };
        let mut left = left_run(false);
        if left.width() + gap + right.width() > available {
            if stage != ranks.last().copied() {
                continue;
            }
            left = left_run(true);
            if left.width() + gap + right.width() > available {
                right = state.right(stage, &segments, true);
            }
            if left.width() + gap + right.width() > available {
                if left.width() > available || segments.iter().any(|s| s.drop_rank == rank::NEVER) {
                    left = state.compact(&segments, contribution.prose());
                }
                right = Run::default();
            }
        }
        let width = right.width() as u16;
        if width > 0 {
            right.paint(
                Rect::new(area.right() - width, area.y, width, 1),
                ink,
                selected,
                muted,
                buf,
                &mut plan,
            );
        }
        left.paint(area, ink, selected, muted, buf, &mut plan);
        break;
    }
    plan
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod status_tests;
