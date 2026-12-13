specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{
    LocksPreviewSummary, PickerOutcome,
    collector::Collector,
    model::{Focus, Model},
    preview,
};
use crate::{WtEnv, WtError, WtResult, display::safe_text};
use ratatui_core::{buffer::Buffer, layout::Rect, terminal::Terminal, widgets::Widget};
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
    let mut hints = vec!["Enter switch"];
    if caps.allow_open_full {
        hints.push("[F] Full");
    }
    hints.extend(["/ filter", "Tab preview", "^N create"]);
    if caps.allow_remove {
        hints.push("^X remove");
    }
    if caps.allow_remove || caps.allow_open_full || caps.allow_exec_agent {
        hints.push("^E agent");
    }
    hints.push("Esc cancel");
    hints.join(" · ")
}
fn draw(area: Rect, buf: &mut Buffer, m: &mut Model, caps: super::PickerCapabilities) {
    m.height = usize::from(area.height.saturating_sub(4));
    m.scroll(0);
    let width = area.width / 2;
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
    Paragraph::new(header).render(Rect::new(0, 0, area.width, area.height.min(1)), buf);
    let left = Rect::new(0, 2, width, m.height as u16);
    let right = Rect::new(width, 2, area.width - width, m.height as u16);
    let rows = m
        .visible()
        .iter()
        .map(|&i| {
            format!(
                "{} {}   {}",
                if Some(i) == m.current() { ">" } else { " " },
                safe_text(&m.rows[i].branch),
                safe_text(&m.rows[i].dirty)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Paragraph::new(rows).render(left, buf);
    let title = ["1 Overview", "2 Diff", "3 Log", "4 Locks"]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i == m.tab {
                format!("[{s}]")
            } else {
                s.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if area.height >= 2 {
        Paragraph::new(title).render(Rect::new(width, 1, area.width - width, 1), buf);
    }
    let body = if let Some(i) = m.current() {
        if m.tab == 0 {
            preview::overview(&m.rows[i])
        } else {
            m.preview.clone()
        }
    } else {
        "No selection".into()
    };
    Paragraph::new(body).render(right, buf);
    if area.height >= 4 {
        Paragraph::new(format!("{}\n{}", safe_text(&m.message), keybar_line(caps)))
            .render(Rect::new(0, area.height - 2, area.width, 2), buf);
    }
}
pub(super) fn run(
    cwd: &Path,
    env: &WtEnv,
    caps: super::PickerCapabilities,
    locks: &dyn Fn(&Path) -> LocksPreviewSummary,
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
    term.draw(|f| draw(f.area(), f.buffer_mut(), &mut m, caps))
        .map_err(err)?;
    let mut pool = Collector::start(cwd, env);
    let mut next = Instant::now();
    let mut dirty = false;
    loop {
        dirty |= pool.poll(&mut m, locks)?;
        if Instant::now() >= next {
            if dirty {
                term.draw(|f| draw(f.area(), f.buffer_mut(), &mut m, caps))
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
    fn text(m: &mut Model) -> String {
        text_with_caps(m, PickerCapabilities::standard(false))
    }
    fn text_with_caps(m: &mut Model, caps: PickerCapabilities) -> String {
        let rect = Rect::new(0, 0, 120, 14);
        let mut b = Buffer::empty(rect);
        draw(rect, &mut b, m, caps);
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
        assert!(screen.contains("^N create"));
        for hint in ["[F] Full", "^X remove", "^E agent"] {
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
        for (t, label) in [(1, "[2 Diff]"), (2, "[3 Log]")] {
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
