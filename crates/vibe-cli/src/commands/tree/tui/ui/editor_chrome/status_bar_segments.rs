#![deny(unsafe_code)]
use super::*;

impl StatusBar<'_> {
    pub(super) fn left(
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
        let sep = if tight { "  " } else { self.separator() };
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
        if let Some(language) = segments.iter().find(|s| s.id == status_id::LANGUAGE) {
            out.segment(
                sep,
                if quiet || tight {
                    language.compact.as_ref().unwrap_or(&language.label)
                } else {
                    &language.label
                },
                language.action.map(Target::CustomAction),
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
    pub(super) fn right(&self, stage: Option<u8>, segments: &[StatusSegment], short: bool) -> Run {
        let mut out = Run::default();
        let quiet = self.mode == StatusBarMode::Quiet;
        let g = self.glyphs;
        for s in segments {
            if matches!(s.id, status_id::LANGUAGE | "indent") {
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
                        out.segment("  ", text, Some(Target::SelectMode(i)));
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
            let clamped = self.effective_width < self.width;
            let mut width = self.width.to_string();
            if clamped && !short && !g.mono {
                width.push_str(&format!(" ({})", self.effective_width));
            }
            let slider = stage.is_none() && !clamped;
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
            if slider {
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
            if slider {
                out.add(" ", None);
                out.add(width, Some(Target::WidthSlider));
            }
        }
        out
    }
}
