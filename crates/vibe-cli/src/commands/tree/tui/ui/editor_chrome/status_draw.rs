#![deny(unsafe_code)]
use super::*;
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
        let message = if state.glyphs.wide_ambiguous {
            super::super::glyphs::ascii_chrome(&message)
        } else {
            message
        };
        let message = if state.chrome_hint.is_some() && message.width() > available {
            message
                .replace(" · ", "  ")
                .replace(" | ", "  ")
                .replace(": ", ":")
        } else {
            message
        };
        buf.set_stringn(area.x, area.y, message, available, ink);
        return plan;
    }
    let mut segments = contribution.status_segments();
    if let Some(i) = segments.iter().position(|s| s.id == status_id::REVIEW) {
        segments.swap(0, i);
        if theme.tier() == Tier::T0 || state.glyphs.ascii() {
            segments[0].label = segments[0].label.replace(" · ", " | ");
        }
    }
    let mut combined = None;
    if !segments.iter().any(|s| s.id == status_id::CHANGELIST)
        && let Some(provider) = contribution.changes()
        && let Some(mark) = provider.line_change(state.line.saturating_sub(1))
        && let Some(mut segment) =
            super::super::change_lane::caret_status_segment(&mark, state.lang)
    {
        if mark.changelist.is_some() && mark.stage == super::super::change_lane::ChangeStage::Staged
        {
            if theme.tier() == Tier::T0 || state.glyphs.ascii() {
                segment.label = segment.label.replace(" · ", " | ");
                segment.compact = segment.compact.map(|s| s.replace(" · ", " | "));
            }
            combined = Some(segments.len());
        }
        segments.push(segment);
    }
    for seg in segments.iter_mut().filter(|s| s.id == status_id::LANGUAGE) {
        if available <= 64
            && let Some(short) = &seg.compact
        {
            seg.label = short.clone();
        } else if state.glyphs.mono {
            seg.label = seg.label.replace('›', ">");
        }
    }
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
    if state.glyphs.wide_ambiguous {
        for seg in &mut segments {
            seg.label = super::super::glyphs::ascii_chrome(&seg.label);
            seg.compact = seg
                .compact
                .as_deref()
                .map(super::super::glyphs::ascii_chrome);
        }
    }
    let combined = combined.and_then(|i| segments[i].compact.as_deref());
    let sep = if theme.tier() == Tier::T0 {
        " | "
    } else {
        state.separator()
    };
    let outline = contribution.outline();
    let heading = if outline.is_empty() {
        state.heading
    } else {
        super::super::contribution::heading_at(&outline, state.line.saturating_sub(1))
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
        let gap = 2 * usize::from(!right.0.is_empty());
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
        if stage >= Some(rank::CHANGELIST) || state.mode == StatusBarMode::Quiet {
            right.fit_list(available.saturating_sub(left.width() + gap), combined, sep);
        }
        if left.width() + gap + right.width() > available {
            if stage != ranks.last().copied() {
                continue;
            }
            left = left_run(true);
            if left.width() + gap + right.width() > available {
                right = state.right(stage, &segments, true);
                right.fit_list(available.saturating_sub(left.width() + gap), combined, sep);
            }
            if left.width() + gap + right.width() > available {
                if left.width() > available || segments.iter().any(|s| s.drop_rank == rank::NEVER) {
                    left = state.compact(&segments, contribution.prose());
                }
                if left.width() > available
                    && let Some(s) = segments.iter().find(|s| s.id == status_id::REVIEW)
                {
                    left = Run::default();
                    left.add(
                        s.compact.as_ref().unwrap_or(&s.label).clone(),
                        s.action.map(Target::CustomAction),
                    );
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
