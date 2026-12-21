#![deny(unsafe_code)]
use super::{
    w4_review_view_tests::{run, *},
    *,
};
use crate::commands::tree::tui::{
    theme::{PaletteName, Tier},
    ui::editor::ReviewViewMode as View,
};
use ratatui_core::backend::Backend;
use ratatui_crossterm::{CrosstermBackend, crossterm::event::KeyModifiers as M};
use std::time::Duration;

fn fixture(n: usize) -> (tempfile::TempDir, WorkspaceApp) {
    let source: String = (0..n).map(|i| format!("fn f{i}() {{}}\n")).collect();
    let (dir, app) = setup("bench.rs", &source, &source);
    drop(app);
    let root = dir.path();
    let path = root.join("bench.rs");
    let head = source.replace("f1()", "one()");
    fs::write(&path, &head).unwrap();
    run(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qam",
            "rename",
        ],
    );
    let index = head.replace("f9()", "nine()");
    fs::write(&path, &index).unwrap();
    run(root, &["add", "bench.rs"]);
    fs::write(&path, index.replace("f6()", "six()")).unwrap();
    let mut a = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    a.lang = UiLang::Ru;
    a.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        root.join("prefs"),
    ));
    a.theme = Theme::new(PaletteName::RosePine, Tier::T3);
    assert!(a.install_editor(Origin::Files, path, None, false, false));
    session(&mut a).refresh_line_map_now();
    command(&mut a, "review.show.review");
    draw(&mut a, 120, 36);
    key(&mut a, K::Char('b'), M::ALT);
    let start = Instant::now();
    loop {
        a.sync_blame();
        if !a.blame.pending() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(5));
    }
    draw(&mut a, 120, 36);
    let s = session(&mut a);
    assert_eq!(s.review_view.view, View::Review);
    assert!(s.live_git.as_ref().unwrap().line_change(6).is_some());
    assert_eq!(s.blame.slot.unwrap().width, 20);
    assert_ne!(
        s.blame_line(0, UiLang::Ru).unwrap().oid,
        s.blame_line(1, UiLang::Ru).unwrap().oid
    );
    (dir, a)
}

// Same Ratatui diff and synchronized-update envelope as the latency gate.
fn wire(old: &Buffer, new: &Buffer) -> usize {
    let mut bytes = Vec::from(b"\x1b[?2026h".as_slice());
    CrosstermBackend::new(&mut bytes)
        .draw(old.diff_iter(new))
        .unwrap();
    bytes.extend_from_slice(b"\x1b[?2026l");
    bytes.len()
}
fn exercise(n: usize, count: usize, gate: bool) {
    let (_d, mut a) = fixture(n);
    let mut failed = Vec::new();
    for (name, w, h, limit) in [
        ("caret", 120, 36, 600),
        ("status", 80, 24, 600),
        ("view", 120, 36, 8192),
        ("base", 120, 36, 8192),
        ("view", 80, 24, 4096),
        ("base", 80, 24, 4096),
        ("type", 120, 36, 600),
    ] {
        let mut old = draw(&mut a, w, h);
        let mut times = vec![];
        let mut sizes = vec![];
        let mut increment = 0;
        for i in 0..count + 4 {
            let start = Instant::now();
            match name {
                "view" => command(
                    &mut a,
                    [
                        "review.show.final",
                        "review.show.review",
                        "review.show.original",
                        "review.show.review",
                    ][i % 4],
                ),
                "base" => command(
                    &mut a,
                    if i % 2 == 0 {
                        "review.base.index"
                    } else {
                        "review.base.head"
                    },
                ),
                "type" => key(&mut a, K::Char('x'), M::NONE),
                _ => key(&mut a, if i % 2 == 0 { K::Down } else { K::Up }, M::NONE),
            }
            let b = draw(&mut a, w, h);
            let bytes = wire(&old, &b);
            let elapsed = start.elapsed();
            let s = session(&mut a);
            assert!(s.blame.enabled);
            match name {
                "view" => assert_eq!(
                    s.review_view.view,
                    [View::Final, View::Review, View::Original, View::Review][i % 4]
                ),
                "base" => assert_eq!(
                    s.review_view.base_kind,
                    if i % 2 == 0 {
                        review_bases::ReviewBaseKind::Index
                    } else {
                        review_bases::ReviewBaseKind::Head
                    }
                ),
                "type" => assert_eq!(s.editor.document().rope().char(i), 'x'),
                _ => assert_eq!(s.location().position.line, 1 - i % 2),
            }
            if i >= 4 {
                times.push(elapsed);
                sizes.push(bytes);
                if name == "status" {
                    let mut oid = |line| {
                        session(&mut a)
                            .blame_line(line, UiLang::Ru)
                            .unwrap()
                            .oid
                            .unwrap()
                    };
                    let from = oid(i % 2);
                    let to = oid(1 - i % 2);
                    let mut fixed = b.clone();
                    let rows = lines(&b);
                    let (y, x) = rows
                        .iter()
                        .enumerate()
                        .rev()
                        .find_map(|(y, row)| {
                            row.find(&to[..7]).map(|p| (y, row[..p].chars().count()))
                        })
                        .unwrap_or_else(|| panic!("{}", rows.join("\n")));
                    for j in 0..7 {
                        let p = ((x + j) as u16, y as u16);
                        assert_eq!(old[p].symbol(), &from[j..j + 1]);
                        fixed[p] = old[p].clone();
                    }
                    increment = increment.max(bytes.saturating_sub(wire(&old, &fixed)));
                }
            }
            old = b;
        }
        times.sort_unstable();
        sizes.sort_unstable();
        let p = (count * 95).div_ceil(100) - 1;
        let max = sizes[count - 1];
        eprintln!(
            "{name} {w}x{h} n={count} p95={:?} wire p95={} max={max} status+{increment}",
            times[p], sizes[p]
        );
        assert!(sizes[0] > 16);
        if gate && (times[p] > Duration::from_millis(8) || max > limit || increment > 40) {
            failed.push((name, w));
        }
        assert_eq!(session(&mut a).review_view.view, View::Review);
    }
    assert!(failed.is_empty(), "over budget: {failed:?}");
}
#[test]
fn smoke() {
    exercise(100, 4, false)
}
#[test]
#[ignore = "release-only 10k editor latency and wire budgets"]
fn w6_git_in_editor_10k_release_perf_gate() {
    exercise(10_000, 40, true)
}
