#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{
    LocksPreviewSummary, PickerOutcome,
    collector::Collector,
    fit::{clip, preview_lines},
    model::{Focus, Model},
    preview,
};
use crate::{WtEnv, WtError, WtResult, display::safe_text};
use console::measure_text_width as cells;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    terminal::Terminal,
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_crossterm::{
    CrosstermBackend,
    crossterm::{
        cursor::{Hide, Show},
        event::{
            self, Event, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
            PushKeyboardEnhancementFlags,
        },
        execute,
        terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
    },
};
use ratatui_widgets::paragraph::Paragraph;
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};
struct Screen {
    keyboard_pushed: bool,
}
impl Drop for Screen {
    fn drop(&mut self) {
        if self.keyboard_pushed {
            let _ = execute!(io::stderr(), PopKeyboardEnhancementFlags);
        }
        let _ = execute!(io::stderr(), Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}
pub(super) fn keybar_line(caps: super::PickerCapabilities) -> String {
    let mut hints = vec!["Enter: switch"];
    if caps.allow_open_full {
        hints.push("F: Full");
    }
    hints.extend(["/: filter", "Tab: preview", "Ctrl+N: create"]);
    if caps.allow_remove {
        hints.push("Ctrl+X: remove");
    }
    if caps.allow_remove || caps.allow_open_full || caps.allow_exec_agent {
        hints.push("Ctrl+E: agent");
    }
    hints.push("Esc: cancel");
    hints.join(" · ")
}
fn draw(area: Rect, buf: &mut Buffer, m: &mut Model, caps: super::PickerCapabilities, rich: bool) {
    m.height = usize::from(area.height.saturating_sub(4));
    m.scroll(0);
    if area.width <= 4 || area.height == 0 {
        return;
    }
    let header = match &m.focus {
        Focus::Name(s) => format!("New branch: {}  [Enter: validate]", safe_text(s)),
        Focus::Confirm(PickerOutcome::Remove(p)) => format!(
            "Remove {} safely? Enter confirms, any other key unmarks",
            safe_text(&p.to_string_lossy())
        ),
        Focus::Confirm(PickerOutcome::Create(s)) => {
            format!("Create {}? Enter confirms", safe_text(s))
        }
        _ => format!("Worktrees    / {}", safe_text(&m.query)),
    };
    let x = area.x + 2;
    let full = area.width - 2;
    let rows = m
        .visible()
        .iter()
        .map(|&i| (i, safe_text(&m.rows[i].branch), safe_text(&m.rows[i].dirty)))
        .collect::<Vec<_>>();
    let names = rows.iter().map(|(_, b, _)| cells(b)).max().unwrap_or(0);
    let states = rows.iter().map(|(_, _, s)| cells(s)).max().unwrap_or(0);
    let available = usize::from(full - 2);
    let width = (names + 2 + states).clamp(available * 3 / 10, available / 2);
    let branch_width = width.saturating_sub(states + 2);
    let active = Style::default().add_modifier(Modifier::REVERSED);
    let right_x = x + width as u16 + 2;
    let preview_width = area.right() - right_x;
    let labels = ["1 Overview", "2 Diff", "3 Log", "4 Locks"];
    let mut tabs = Line::default();
    for (i, label) in labels.iter().enumerate() {
        if i > 0 {
            tabs.push_span(" ");
        }
        if i != m.tab {
            tabs.push_span(*label);
        } else if rich {
            tabs.push_span(Span::styled(*label, active));
        } else {
            tabs.push_span(format!("[{label}]"));
        }
    }
    let shared = tabs.width() <= usize::from(preview_width) && cells(&header) <= width;
    Paragraph::new(header).render(
        Rect::new(x, area.y, if shared { width as u16 } else { full }, 1),
        buf,
    );
    if shared || area.height >= 2 {
        let y = area.y + u16::from(!shared);
        if tabs.width() > usize::from(preview_width) {
            let label = clip(labels[m.tab], preview_width.into(), rich, false);
            tabs = if rich {
                Line::from(Span::styled(label, active))
            } else {
                Line::from(clip(
                    &format!("[{label}]"),
                    preview_width.into(),
                    false,
                    false,
                ))
            };
        }
        tabs.render(Rect::new(right_x, y, preview_width, 1), buf);
    }
    for (n, (i, branch, state)) in rows.iter().enumerate() {
        let y = area.y + 2 + n as u16;
        let branch = clip(branch, branch_width, rich, false);
        let selected = Some(*i) == m.current();
        if selected && !rich {
            buf.set_string(area.x, y, ">", Style::default());
        }
        let style = if rich && selected {
            active
        } else {
            Style::default()
        };
        let gap = width.saturating_sub(states + cells(&branch));
        let row = format!("{branch}{}{state}", " ".repeat(gap));
        buf.set_string(x, y, clip(&row, width, rich, false), style);
        buf.set_style(Rect::new(x, y, width as u16, 1), style);
    }
    let right = Rect::new(
        right_x,
        area.y.saturating_add(2),
        preview_width,
        m.height as u16,
    );
    let body = if let Some(i) = m.current() {
        if m.tab == 0 {
            preview::overview(&m.rows[i])
        } else {
            m.preview.clone()
        }
    } else {
        "No selection".into()
    };
    Paragraph::new(preview_lines(&body, m.tab, right.width.into(), rich).join("\n"))
        .render(right, buf);
    if area.height >= 4 {
        Paragraph::new(format!("{}\n{}", safe_text(&m.message), keybar_line(caps)))
            .render(Rect::new(x, area.bottom() - 2, full, 2), buf);
    }
}
pub(super) fn run(
    cwd: &Path,
    env: &WtEnv,
    caps: super::PickerCapabilities,
    locks: &dyn Fn(&Path) -> LocksPreviewSummary,
    rich: bool,
) -> WtResult<PickerOutcome> {
    let err = |e| WtError::io("interactive terminal", e);
    terminal::enable_raw_mode().map_err(err)?;
    let mut restore = Screen {
        keyboard_pushed: false,
    };
    execute!(io::stderr(), EnterAlternateScreen, Hide).map_err(err)?;
    restore.keyboard_pushed = execute!(
        io::stderr(),
        PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
        )
    )
    .is_ok();
    let mut term = Terminal::new(CrosstermBackend::new(io::stderr())).map_err(err)?;
    let mut m = Model {
        message: "Reading worktree inventory…".into(),
        ..Default::default()
    };
    term.draw(|f| draw(f.area(), f.buffer_mut(), &mut m, caps, rich))
        .map_err(err)?;
    let mut pool = Collector::start(cwd, env);
    let mut next = Instant::now();
    let mut dirty = false;
    loop {
        dirty |= pool.poll(&mut m, locks)?;
        if Instant::now() >= next {
            if dirty {
                term.draw(|f| draw(f.area(), f.buffer_mut(), &mut m, caps, rich))
                    .map_err(err)?;
                dirty = false;
            }
            next = Instant::now() + Duration::from_millis(33);
        }
        if event::poll(next.saturating_duration_since(Instant::now())).map_err(err)? {
            match event::read().map_err(err)? {
                Event::Key(k) if k.kind == KeyEventKind::Press => {
                    if let Some(out) = m.key_with_capabilities(k, caps) {
                        return Ok(out);
                    }
                    dirty = true;
                }
                Event::Resize(..) => dirty = true,
                _ => (),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Coverage, PickerCapabilities, fuzzy, model::Row};
    use super::*;
    #[test]
    fn aligned_states_and_full_selection_across_visible_width() {
        let area = Rect::new(0, 0, 80, 14);
        let mut m = Model::default();
        for (branch, dirty) in [
            ("main", "dirty"),
            ("feat/界", "clean"),
            (
                "topic/very-long-branch-name-that-needs-shortening",
                "pending",
            ),
        ] {
            m.rows.push(Row {
                branch: branch.into(),
                dirty: dirty.into(),
                ..Default::default()
            });
        }
        m.rank();
        for rich in [true, false] {
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &mut m, PickerCapabilities::default(), rich);
            // 38 cells for the left pane, reserving 7 for the longest state.
            for (y, state) in [(2, "clean"), (3, "dirty"), (4, "pending")] {
                let actual: String = (33..40).map(|x| buf[(x, y)].symbol()).collect();
                assert_eq!(actual.trim_end(), state);
                assert!((31..33).all(|x| buf[(x, y)].symbol() == " "));
                assert!(
                    (2..40)
                        .all(|x| buf[(x, y)].modifier.contains(Modifier::REVERSED)
                            == (rich && y == 2))
                );
                assert!((40..42).all(|x| buf[(x, y)].modifier.is_empty()));
            }
            assert_eq!(buf[(30, 4)].symbol(), if rich { "…" } else { "." });
            assert_eq!(buf[(0, 2)].symbol(), if rich { " " } else { ">" });
            assert_eq!(buf[(42, 0)].modifier.contains(Modifier::REVERSED), rich);
            assert_eq!(buf[(42, 0)].symbol(), if rich { "1" } else { "[" });
        }
    }

    #[test]
    fn preview_preserves_path_tail_wraps_prose_and_marks_code_cuts() {
        let path = "Path:        /tmp/some/long/parent/folder/界-topic";
        let prose = "Remediation: Close listed applications and terminals; retry";
        let code = "+ let value = 界界界界界界界界界界界界;";
        for rich in [true, false] {
            let mark = if rich { "…" } else { "..." };
            for width in 1..40 {
                for (tab, line) in [(0, path), (1, code), (2, code), (3, prose)] {
                    assert!(
                        preview_lines(line, tab, width, rich)
                            .iter()
                            .all(|s| cells(s) <= width)
                    );
                }
            }
            assert!(preview_lines(path, 0, 26, rich)[0].ends_with(&format!("{mark}/界-topic")));
            assert!(preview_lines(code, 1, 24, rich)[0].ends_with(mark));
            let wrapped = preview_lines(prose, 3, 30, rich);
            assert!(wrapped.len() > 1 && wrapped[1].starts_with("             "));
            assert_eq!(
                wrapped
                    .iter()
                    .map(|s| s.trim())
                    .collect::<Vec<_>>()
                    .join(" "),
                prose
            );
        }
    }

    #[test]
    fn complete_empty_locks_and_commit_counts() {
        use super::super::collector::integration;
        let mut m = Model::default();
        m.rows.push(Row {
            branch: "main".into(),
            integration: integration(1),
            hook: "unknown".into(),
            ..Default::default()
        });
        m.rank();
        let screen = text(&mut m);
        assert!(screen.contains("Integration: 1 commit outside base"));
        assert!(!screen.contains("Hook:"));
        assert_eq!(integration(2), "2 commits outside base");
        m.tab = 3;
        m.preview = preview::lock_text(LocksPreviewSummary {
            coverage: Coverage::Complete,
            ..Default::default()
        });
        assert!(text(&mut m).contains("No active locks."));
        m.preview = preview::lock_text(Default::default());
        assert!(text(&mut m).contains("not clearance"));
        assert!(!text(&mut m).contains("No active locks."));
    }
    fn text(m: &mut Model) -> String {
        text_with_caps(m, PickerCapabilities::standard(false))
    }
    fn text_with_caps(m: &mut Model, caps: PickerCapabilities) -> String {
        let rect = Rect::new(0, 0, 120, 14);
        let mut b = Buffer::empty(rect);
        draw(rect, &mut b, m, caps, true);
        b.content.iter().map(|c| c.symbol()).collect()
    }
    #[test]
    fn selector_only_capabilities_block_remove_open_full_and_exec_agent_and_trim_keybar() {
        use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
        let caps = PickerCapabilities::selector_only();
        let mut m = Model::default();
        m.rows.push(Row {
            path: "tree".into(),
            ..Default::default()
        });
        m.rank();
        let key = |k| KeyEvent::new(k, M::NONE);
        let ctrl = |c| KeyEvent::new(K::Char(c), M::CONTROL);
        for k in [
            ctrl('x'),
            key(K::F(11)),
            key(K::Char('f')),
            KeyEvent::new(K::Char('z'), M::ALT),
            ctrl('e'),
        ] {
            m.message.clear();
            assert_eq!(m.key_with_capabilities(k, caps), None);
            assert!(matches!(m.focus, Focus::Nav));
            assert!(m.message.contains("Selection mode"));
        }
        let screen = text_with_caps(&mut m, caps);
        assert!(screen.contains("Ctrl+N: create"));
        for hint in ["F: Full", "Ctrl+X: remove", "Ctrl+E: agent"] {
            assert!(!screen.contains(hint));
        }
        assert_eq!(
            m.key_with_capabilities(key(K::Enter), caps),
            Some(PickerOutcome::Switch("tree".into()))
        );
        assert_eq!(m.key_with_capabilities(ctrl('n'), caps), None);
        for c in "topic/sel".chars() {
            assert_eq!(m.key_with_capabilities(key(K::Char(c)), caps), None);
        }
        assert_eq!(m.key_with_capabilities(key(K::Enter), caps), None);
        assert!(
            matches!(&m.focus,Focus::Confirm(PickerOutcome::Create(name)) if name=="topic/sel")
        );
        assert_eq!(
            m.key_with_capabilities(key(K::Enter), caps),
            Some(PickerOutcome::Create("topic/sel".into()))
        );
    }
    #[test]
    fn actions_preserve_marked_target_and_require_confirmation() {
        use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
        let mut m = Model::default();
        m.rows.push(Row {
            path: "tree".into(),
            ..Default::default()
        });
        m.rank();
        let ctrl = |c| KeyEvent::new(K::Char(c), M::CONTROL);
        let key = |k| KeyEvent::new(k, M::NONE);
        assert_eq!(m.key(ctrl('e'), false), None);
        assert!(m.message.contains("vibe wt agent"));
        assert_eq!(
            m.key(ctrl('e'), true),
            Some(PickerOutcome::ExecAgent("tree".into()))
        );
        assert_eq!(m.key(ctrl('x'), false), None);
        assert_eq!(
            m.key(key(K::Enter), false),
            Some(PickerOutcome::Remove("tree".into()))
        );
        m.focus = Focus::Nav;
        assert_eq!(
            m.key(key(K::Enter), false),
            Some(PickerOutcome::Switch("tree".into()))
        );
        m.query = "bad..name".into();
        m.key(ctrl('n'), false);
        m.key(key(K::Enter), false);
        assert!(matches!(m.focus, Focus::Name(_)));
        m.focus = Focus::Name("topic/ok".into());
        assert_eq!(m.key(key(K::Enter), false), None);
        assert_eq!(
            m.key(key(K::Enter), false),
            Some(PickerOutcome::Create("topic/ok".into()))
        );
        assert_eq!(m.key(key(K::Esc), false), Some(PickerOutcome::Cancelled));
    }
    #[test]
    fn viewport_and_preview_tabs() {
        let mut m = Model::default();
        for n in 0..1500 {
            let mut r = Row {
                branch: format!("b{n:04}"),
                ..Default::default()
            };
            r.index();
            m.rows.push(r);
        }
        m.rank();
        let first = text(&mut m);
        assert!(first.contains("b0000") && !first.contains("b1499"));
        m.scroll(1499);
        assert!(text(&mut m).contains("b1499"));
        assert_eq!(m.visible().len(), 10);
        for (t, label) in [(1, "2 Diff"), (2, "3 Log")] {
            m.tab = t;
            m.preview = "bounded output".into();
            let s = text(&mut m);
            assert!(s.contains(label) && s.contains("bounded output"));
        }
        m.tab = 3;
        for coverage in [Coverage::Complete, Coverage::Partial, Coverage::Unavailable] {
            let fake = |_: &Path| LocksPreviewSummary {
                coverage,
                blockers: vec!["editor process".into()],
                ..Default::default()
            };
            m.preview = preview::lock_text(fake(Path::new(".")));
            let s = text(&mut m);
            assert!(s.contains("editor process"));
            assert_eq!(s.contains("not clearance"), coverage != Coverage::Complete);
        }
        assert!(fuzzy::score("ab", "ab-test") > fuzzy::score("ab", "a-test-b"));
        m.query = "B1499".into();
        m.rank();
        assert_eq!(m.order.len(), 1);
    }
}
