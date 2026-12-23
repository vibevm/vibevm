#![deny(unsafe_code)]

use super::{
    super::{
        Screen, WorkspaceApp,
        dir_prober::{ProbeOwner, Update},
        files_bridge,
    },
    measuring_backend::*,
    surface::{LatencySurface, OverlaySurface, surface_spec},
};
use ratatui_core::{
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

fn key(code: K) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn alt(c: char) -> Event {
    Event::Key(KeyEvent::new(K::Char(c), KeyModifiers::ALT))
}

fn terminal() -> MeasuredTerminal {
    Terminal::with_options(
        MeasuringBackend::new(CountingWriter::default()),
        TerminalOptions {
            viewport: Viewport::Fixed(Rect::new(0, 0, 120, 36)),
        },
    )
    .unwrap()
}

fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "fixture not ready");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[derive(Clone, Copy)]
enum Budget {
    Nav(LatencySurface),
    Page,
    Modal,
    Tab(Screen, Screen),
    Message,
    Ghost,
}
use Budget::*;

#[derive(Default)]
struct Report {
    rows: Vec<String>,
    failures: Vec<String>,
}

fn point(
    report: &mut Report,
    label: &str,
    baseline: &str,
    budget: Budget,
    mut sample: impl FnMut() -> EventFrameMetrics,
) {
    let (ms, bytes) = match budget {
        Nav(surface) => {
            let spec = surface_spec(surface);
            assert!(spec.strict_in_w1);
            (spec.max_p95_ms, spec.max_nav_bytes)
        }
        Page => (16., 8192),
        Modal | Tab(_, _) => (16., 10240),
        Message => (8., 450),
        Ghost => (1., 0),
    };
    sample(); // warm-up
    let mut times = Vec::new();
    let mut max_dirty = 0;
    let mut valid = true;
    let mut max_bytes = 0;
    for _ in 0..30 {
        let m = sample();
        assert!(m.sync_balanced, "{label}: unbalanced frame");
        if matches!(budget, Ghost) {
            assert!(
                !m.rendered && m.dirty_cells == 0 && m.flushes == 0,
                "{label}: ghost redraw"
            );
        } else {
            valid &= m.rendered && m.flushes > 0 && m.dirty_cells > 0;
        }
        times.push(m.elapsed.as_secs_f64() * 1000.);
        max_dirty = max_dirty.max(m.dirty_cells);
        max_bytes = max_bytes.max(m.ansi_bytes);
    }
    times.sort_by(f64::total_cmp);
    let median = (times[14] + times[15]) / 2.;
    let p95 = times[28]; // nearest rank ceil(0.95 * 30)
    let pass = valid && p95 <= ms && max_bytes <= bytes;
    let status = if pass { "PASS" } else { "FAIL" };
    report.rows.push(format!(
        "| {label} | {baseline} | {median:.4}/{p95:.4} | {max_dirty} | {max_bytes} | {ms} ms / {bytes} B | {status} |"
    ));
    if !pass {
        report.failures.push(label.to_owned());
    }
}

fn ghosts(
    report: &mut Report,
    name: &str,
    baseline: [&str; 2],
    app: &mut WorkspaceApp,
    term: &mut MeasuredTerminal,
) {
    let release = Event::Key(KeyEvent::new_with_kind(
        K::Down,
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ));
    let moved = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 20,
        row: 10,
        modifiers: KeyModifiers::NONE,
    });
    for ((action, event), before) in [("Release", release), ("Moved", moved)]
        .into_iter()
        .zip(baseline)
    {
        point(report, &format!("{name} {action}"), before, Ghost, || {
            measure_event_and_frame(term, &event, app)
        });
    }
}

fn populate(app: &mut WorkspaceApp, root: &Path, names: &[String]) {
    app.files.visible_probe_requests(&mut app.prober);
    let entries = names.iter().map(|name| (root.join(name), false)).collect();
    app.files
        .apply_probe_updates(ProbeOwner::FilesLeft, Update::Files(entries, false));
}

fn files_and_markdown(report: &mut Report, root: &Path) {
    let names: Vec<_> = (0..500).map(|i| format!("file-{i:03}.txt")).collect();
    for name in &names {
        fs::write(root.join(name), "hello\n").unwrap();
    }
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    populate(&mut app, root, &names);
    let mut term = terminal();
    measure_frame(&mut term, &mut app);
    ghosts(
        report,
        "Files",
        ["0.191/0.276", "0.249/0.293"],
        &mut app,
        &mut term,
    );
    for (action, code, reset, before, budget) in [
        (
            "Down",
            K::Down,
            K::Up,
            "0.281/0.333",
            Nav(LatencySurface::Screen(Screen::Files)),
        ),
        ("PageDown", K::PageDown, K::PageUp, "0.279/0.334", Page),
        ("Modal", K::F(7), K::Esc, "0.288/0.306", Modal),
    ] {
        point(report, &format!("Files {action}"), before, budget, || {
            let m = measure_event_and_frame(&mut term, &key(code), &mut app);
            measure_event_and_frame(&mut term, &key(reset), &mut app);
            m
        });
    }
    let path = root.join("doc.md");
    fs::write(&path, text(2 * 1024 * 1024, false)).unwrap();
    let _ = app.open_editor(files_bridge::Origin::Files, path, None);
    measure_frame(&mut term, &mut app);
    assert!(app.last_draw_skipped_background());
    ghosts(
        report,
        "Markdown 2 MiB Live",
        ["333.480/340.375", "333.695/338.665"],
        &mut app,
        &mut term,
    );
}

fn text(size: usize, long: bool) -> String {
    let mut out = String::new();
    for i in 0.. {
        if long {
            let width = (1 + i % 4) * 4096;
            out.push_str(&format!("{i}: {}\n", "**item** `code` ".repeat(1024))[..width - 1]);
            out.push('\n');
        } else {
            out.push_str(&format!(
                "# Heading {i}\n\n- **item** with `code`\n\n```rust\nlet n = {i};\n```\n\n"
            ));
        }
        if out.len() >= size {
            out.truncate(size);
            return out;
        }
    }
    unreachable!()
}

fn viewers(report: &mut Report, root: &Path) {
    let right = root.join("right");
    fs::create_dir(&right).unwrap();
    let mut term = terminal();
    for (name, size, long, baseline) in [
        (
            "100 KiB",
            102400,
            false,
            ["0.198/0.217", "0.201/0.211", "0.571/0.599"],
        ),
        (
            "2 MiB",
            2097152,
            false,
            ["0.200/0.219", "0.201/0.216", "1.074/1.151"],
        ),
        (
            "long",
            102400,
            true,
            ["0.149/0.164", "0.135/0.148", "0.560/0.577"],
        ),
    ] {
        fs::write(root.join("view.txt"), text(size, long)).unwrap();
        let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
        populate(&mut app, root, &["view.txt".into()]);
        measure_frame(&mut term, &mut app);
        measure_event_and_frame(&mut term, &key(K::Down), &mut app);
        let search = [K::Char('/'), K::Char('i'), K::Char('t'), K::Enter];
        for ((action, codes, budget), before) in [
            (
                "Down",
                &[K::Down][..],
                Nav(LatencySurface::Overlay(OverlaySurface::Viewer)),
            ),
            ("PageDown", &[K::PageDown], Page),
            ("Search", &search, Modal),
        ]
        .into_iter()
        .zip(baseline)
        {
            let events: Vec<_> = codes.iter().copied().map(key).collect();
            point(
                report,
                &format!("Viewer {name} {action}"),
                before,
                budget,
                || {
                    measure_event_and_frame(&mut term, &key(K::F(3)), &mut app);
                    assert!(app.files.is_busy());
                    wait(|| {
                        let _ = app.files.tick();
                        !app.files.is_busy() && app.files.captures()
                    });
                    measure_frame(&mut term, &mut app);
                    let m = measure_batch(&mut term, &events, &mut app);
                    measure_event_and_frame(&mut term, &key(K::Esc), &mut app);
                    assert!(!app.files.captures());
                    m
                },
            );
        }
    }
    for (dir, value) in [(root, "old"), (right.as_path(), "new")] {
        let body: String = (0..1500)
            .map(|i| format!("row {i:04} {}\n", if i % 7 == 0 { value } else { "same" }))
            .collect();
        fs::write(dir.join("diff.txt"), body).unwrap();
    }
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    assert!(app.files.retarget_dual(root.into(), right));
    populate(&mut app, root, &["diff.txt".into()]);
    measure_frame(&mut term, &mut app);
    measure_event_and_frame(&mut term, &key(K::Down), &mut app);
    for (action, code, before, budget) in [
        ("Open", None, "7.377/9.292", Modal),
        (
            "Down",
            Some(K::Down),
            "0.088/0.099",
            Nav(LatencySurface::Overlay(OverlaySurface::DiffViewer)),
        ),
        ("PageDown", Some(K::PageDown), "0.079/0.095", Page),
    ] {
        point(
            report,
            &format!("DiffViewer {action}"),
            before,
            budget,
            || {
                let start = Instant::now();
                app.files.open_diff_for_selected_pair();
                let mut frame = measure_frame(&mut term, &mut app);
                frame.elapsed = start.elapsed();
                assert!(app.files.captures());
                let m = if let Some(code) = code {
                    app.files.wait_diff();
                    measure_frame(&mut term, &mut app);
                    measure_event_and_frame(&mut term, &key(code), &mut app)
                } else {
                    EventFrameMetrics {
                        rendered: true,
                        frame,
                    }
                };
                measure_event_and_frame(&mut term, &key(K::Esc), &mut app);
                assert!(!app.files.captures());
                m
            },
        );
    }
}

fn repo(root: &Path) {
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q", "-b", "main"]);
    let write = |value: &str| {
        for i in 0..50 {
            fs::write(
                root.join(format!("f{i:02}.txt")),
                format!("{value}\n").repeat(if i == 0 { 200 } else { 1 }),
            )
            .unwrap();
        }
    };
    write("old");
    git(&["add", "."]);
    for i in 0..200 {
        git(&["commit", "--allow-empty", "-qm", &format!("change {i:03}")]);
        if i < 49 {
            git(&["branch", &format!("feat/b-{i:02}")]);
        }
    }
    write("new");
}

fn git_app(root: &Path, screen: Screen, term: &mut MeasuredTerminal) -> WorkspaceApp {
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    app.active = screen;
    if screen == Screen::Commit {
        app.commit.load_sync_for_test(root);
    }
    if screen == Screen::Log {
        app.log.load_sync_for_test(root);
    }
    if screen == Screen::Branches {
        app.active = Screen::Worktrees;
        measure_event_and_frame(term, &alt(Screen::Branches.digit()), &mut app);
        wait(|| {
            app.branches.poll();
            !app.branches.is_loading()
        });
        assert!(app.branches.inventory.is_some());
    }
    measure_frame(term, &mut app);
    app
}

fn git_screens(report: &mut Report, root: &Path) {
    repo(root);
    let mut term = terminal();
    for (screen, baseline) in [
        (
            Screen::Commit,
            ["0.290/0.313", "0.466/0.491", "0.575/0.593"],
        ),
        (Screen::Log, ["0.181/0.210", "0.187/0.259", "0.287/0.303"]),
        (
            Screen::Branches,
            ["0.199/0.206", "0.177/0.269", "0.369/0.389"],
        ),
    ] {
        for ((action, code, budget), before) in [
            ("Down", K::Down, Nav(LatencySurface::Screen(screen))),
            ("PageDown", K::PageDown, Page),
            ("Modal", K::F(2), Modal),
        ]
        .into_iter()
        .zip(baseline)
        {
            point(
                report,
                &format!("{screen:?} {action}"),
                before,
                budget,
                || {
                    let mut app = git_app(root, screen, &mut term);
                    if matches!(screen, Screen::Commit | Screen::Log) && code == K::Down {
                        measure_event_and_frame(&mut term, &key(K::Down), &mut app);
                    }
                    if screen == Screen::Commit && code == K::PageDown {
                        measure_event_and_frame(&mut term, &key(K::Tab), &mut app);
                    }
                    measure_event_and_frame(&mut term, &key(code), &mut app)
                },
            );
        }
    }
    point(report, "Commit Message", "0.433/0.448", Message, || {
        let mut app = git_app(root, Screen::Commit, &mut term);
        app.commit.focus_message();
        measure_frame(&mut term, &mut app);
        measure_event_and_frame(&mut term, &key(K::Char('a')), &mut app)
    });
    for (from, to, before) in [
        (Screen::Files, Screen::Commit, "0.203/0.224"),
        (Screen::Commit, Screen::Log, "0.281/0.338"),
        (Screen::Worktrees, Screen::Branches, "248.865/249.879"),
        (Screen::Branches, Screen::Files, "0.286/0.348"),
    ] {
        point(
            report,
            &format!("Tabs: {from:?} → {to:?}"),
            before,
            Tab(from, to),
            || {
                let mut app = git_app(root, from, &mut term);
                let m = measure_event_and_frame(&mut term, &alt(to.digit()), &mut app);
                assert_eq!(app.active, to);
                if to == Screen::Branches {
                    assert!(app.branches.is_loading());
                    wait(|| {
                        app.branches.poll();
                        !app.branches.is_loading()
                    });
                }
                m
            },
        );
    }
}

#[path = "markdown_tracking.rs"]
mod markdown_tracking;

#[test]
#[ignore = "Tier 2 --release latency budget gate"]
fn w1_tier2_release_latency_gate() {
    assert!(!cfg!(debug_assertions), "run this gate with --release");
    let mut report = Report::default();
    files_and_markdown(&mut report, tempfile::tempdir().unwrap().path());
    viewers(&mut report, tempfile::tempdir().unwrap().path());
    git_screens(&mut report, tempfile::tempdir().unwrap().path());
    println!("\nБыло / стало · 120×36 · N=30 · peak cells and bytes");
    println!(
        "| Scenario | Baseline p50/p95 (ms) | W1 p50/p95 (ms) | Dirty cells | ANSI B | Budget | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---|");
    println!("{}", report.rows.join("\n"));
    markdown_tracking::run(&mut report.failures);
    let mut failures = report.failures;
    super::editor_rows::run_tier2(&mut failures);
    assert!(failures.is_empty(), "budget violations: {failures:?}");
}

#[test]
#[ignore = "Tier 2 --release syntax latency & cascade probe"]
fn w1c_syntax_release_probe() {
    assert!(!cfg!(debug_assertions), "run this probe with --release");
    let failures = super::syntax_rows::run_tier2_report();
    assert!(failures.is_empty(), "syntax violations: {failures:?}");
}

#[test]
#[ignore = "release diff navigation latency and terminal traffic"]
fn w2_diff_rust_sbs_budget_ruling_t3_and_t2() {
    use crate::commands::{
        tg_i18n::UiLang,
        tree::tui::{
            theme::{PaletteName, Theme, Tier},
            ui::diff::*,
        },
    };
    let source = include_str!("../commit/diff_actions.rs");
    let changed = source.replace("self.", "state.");
    let mut t3_sbs_page = None;
    for tier in [Tier::T3, Tier::T2] {
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        for view_mode in [DiffViewMode::Unified, DiffViewMode::SideBySide] {
            for page in [false, true] {
                let mut bytes = vec![];
                let mut times = vec![];
                for _ in 0..30 {
                    let mut term = terminal();
                    let mut view = DiffViewState::new(
                        DiffDocument::compare(source, &changed, WhitespaceMode::None, false),
                        DiffPrefs {
                            view_mode,
                            context_lines: 50,
                            ..Default::default()
                        },
                        Some(Path::new("diff_actions.rs")),
                    );
                    let mut draw = |v: &mut DiffViewState| {
                        measure_draw(&mut term, |a, b| v.draw(a, true, UiLang::En, &theme, b))
                    };
                    draw(&mut view);
                    if page {
                        for _ in 0..35 {
                            view.down();
                        }
                        draw(&mut view);
                    }
                    let start = Instant::now();
                    if page {
                        view.page_down();
                    } else {
                        view.down();
                    }
                    let frame = draw(&mut view);
                    times.push(start.elapsed());
                    bytes.push(frame.ansi_bytes);
                    assert!(frame.sync_balanced);
                }
                times.sort();
                bytes.sort();
                let ms = times[28].as_secs_f64() * 1000.;
                let ansi = bytes[28];
                let action = if page { "PageDown" } else { "cursor" };
                eprintln!("Rust {tier:?} 120x36 {view_mode:?} {action}: p95 {ms:.3} ms / {ansi} B");
                if !cfg!(debug_assertions) {
                    // Only syntax-highlighted SBS PageDown gets the approved 12 KiB
                    // exception. T2 must also stay within the measured T3 traffic.
                    let limit = if !page {
                        600
                    } else if view_mode == DiffViewMode::Unified {
                        8192
                    } else if tier == Tier::T3 {
                        t3_sbs_page = Some(ansi);
                        12_288
                    } else {
                        t3_sbs_page.expect("measure T3 before T2")
                    };
                    assert!(ms <= if page { 16. } else { 8. });
                    assert!(
                        ansi <= limit,
                        "{tier:?} {view_mode:?} {action}: {ansi} B exceeds {limit} B"
                    );
                }
            }
        }
    }
}
