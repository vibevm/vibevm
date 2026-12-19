#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::{Screen, WorkspaceApp, shell, subshell};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use UiLang::*;
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
pub(super) fn git(root: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
pub(super) fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path();
    git(p, &["init", "-qb", "main"]);
    git(p, &["config", "user.name", "Alice"]);
    git(p, &["config", "user.email", "alice@example.invalid"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    git(p, &["config", "tag.gpgsign", "false"]);
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
    std::fs::create_dir(p.join("src")).unwrap();
    std::fs::write(p.join("src/a"), "hello\n").unwrap();
    git(p, &["add", "src/a"]);
    git(p, &["commit", "-qm", "tip", "-m", "body line"]);
    tmp
}
pub(super) fn loaded(p: &Path) -> LogScreenState {
    let mut s = LogScreenState::default();
    s.load_sync_for_test(p);
    s
}
pub(super) fn event(k: K, m: M) -> Event {
    Event::Key(KeyEvent::new(k, m))
}
pub(super) fn key(s: &mut LogScreenState, k: K) {
    s.handle(&event(k, M::NONE), false, En);
}
fn ctrl(s: &mut LogScreenState, c: char) {
    s.handle(&event(K::Char(c), M::CONTROL), false, En);
}
fn type_in(s: &mut LogScreenState, text: &str) {
    for c in text.chars() {
        key(s, K::Char(c));
    }
}
pub(super) fn wait(s: &mut LogScreenState, done: impl Fn(&LogScreenState) -> bool) {
    let start = Instant::now();
    while !done(s) {
        assert!(start.elapsed() < Duration::from_secs(12), "{:?}", s.notice);
        s.poll();
        std::thread::yield_now();
    }
}
pub(super) fn snapshot(s: &LogScreenState, w: u16, h: u16, l: UiLang, t: Tier) -> String {
    let r = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(r);
    s.draw(r, &mut b, &Theme::new(PaletteName::RosePine, t), l);
    (0..h)
        .map(|y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn cached_render_after_removal_all_layouts_languages_tiers() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    tmp.close().unwrap();
    for tier in [Tier::T0, Tier::T3] {
        for l in [En, Ru] {
            s.branches_open = None;
            s.focus = Pane::Table;
            for (w, h) in [(140, 38), (100, 30), (72, 24), (58, 24)] {
                let text = snapshot(&s, w, h, l, tier);
                assert!(
                    text.contains("tip")
                        && !text.contains("[HEAD]")
                        && text.contains(l.tr("Commits", "Коммиты")),
                    "{text}"
                );
                assert!(
                    text.contains(if tier == Tier::T0 { "*" } else { "●" }),
                    "{text}"
                );
                assert_eq!(text.contains(l.tr("Branches", "Ветки")), w == 140);
                assert_eq!(text.contains(l.tr("Details", "Детали")), w != 58);
                if w >= 96 {
                    assert!(
                        text.lines()
                            .nth(3)
                            .unwrap()
                            .contains(l.tr("Author", "Автор"))
                    );
                }
                if l == Ru {
                    assert!(
                        !text.contains("BRANCH")
                            && !text.contains("Branch")
                            && !text.contains("Author")
                            && !text.contains("Details")
                    );
                } else if tier == Tier::T0 {
                    assert!(text.is_ascii(), "{text}");
                }
            }
            key(&mut s, K::Tab);
            let details = snapshot(&s, 58, 24, l, tier);
            assert!(
                details.contains("body line") && details.contains("src/a"),
                "{details}"
            );
            key(&mut s, K::Char('b'));
            assert!(snapshot(&s, 58, 24, l, tier).contains("main"));
            s.branches_open = None;
            s.focus = Pane::Table;
            snapshot(&s, 100, 30, l, tier);
            key(&mut s, K::Char('b'));
            let top = snapshot(&s, 100, 30, l, tier);
            assert!(
                top.contains(l.tr("Branches", "Ветки"))
                    && top.contains(l.tr("Details", "Детали"))
                    && top.contains("tip"),
                "{top}"
            );
            assert_eq!(
                LogLayoutMode::for_size(100, 30, true),
                LogLayoutMode::TwoPaneBranchesTop
            );
        }
    }
    assert!(s.worker.is_none());
}
#[test]
fn batches_generation_cancellation_and_recent_details() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    let row = s.commits[0].clone();
    let mut d = s.details().unwrap().clone();
    s.reset(tmp.path().into());
    let generation = s.query_gen;
    s.accept(generation, Reply::Batch(vec![row.clone(); 100]));
    let first = s.graph_rows.clone();
    s.accept(generation, Reply::Batch(vec![row.clone(); 500]));
    assert_eq!(s.graph_rows.len(), 600);
    assert_eq!(&s.graph_rows[..100], first);
    for i in 0..65 {
        d.oid = i.to_string();
        s.cache(d.clone());
    }
    assert_eq!(s.details_cache.len(), 64);
    assert_eq!(s.details_cache.back().unwrap().oid, "1");
    let old = s.cancel.clone();
    ctrl(&mut s, 'r');
    assert!(old.load(Ordering::Acquire));
    s.accept(generation, Reply::Batch(vec![row]));
    assert!(s.commits.is_empty() && s.graph_rows.is_empty());
    wait(&mut s, |s| !s.streaming && s.details().is_some());
    assert_eq!(s.commits.len(), 2);
    key(&mut s, K::Char(' '));
    key(&mut s, K::Down);
    key(&mut s, K::Insert);
    assert!(snapshot(&s, 100, 30, En, Tier::T0).contains("2 selected"));
    assert!(s.details_pending.is_some());
}
#[test]
fn compose_filters_jump_and_patch() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    key(&mut s, K::Char('f'));
    assert!(s.filter.only_my_family);
    key(&mut s, K::Char('/'));
    type_in(&mut s, "tip");
    key(&mut s, K::Tab);
    type_in(&mut s, "Alice");
    key(&mut s, K::Tab);
    type_in(&mut s, "src/a");
    key(&mut s, K::Enter);
    wait(&mut s, |s| !s.streaming);
    assert_eq!(s.commits.len(), 1, "{:?}", s.notice);
    assert_eq!(s.filter.author.as_deref(), Some("Alice"));
    assert_eq!(s.filter.paths, ["src/a"]);
    assert!(s.filter.only_my_family);
    key(&mut s, K::Char('/'));
    ctrl(&mut s, 'u');
    wait(&mut s, |s| !s.streaming);
    assert_eq!(s.filter, LogFilter::default());
    for (query, i) in [("HEAD~1".to_owned(), 1), (s.commits[0].oid.clone(), 0)] {
        ctrl(&mut s, 'g');
        type_in(&mut s, &query);
        key(&mut s, K::Enter);
        wait(&mut s, |s| s.cursor == i);
    }
    key(&mut s, K::F(3));
    wait(&mut s, |s| s.captures());
    assert!(matches!(&s.overlay,Some(Overlay::Diff(text,_)) if text.contains("+hello")));
}
fn confirm(s: &mut LogScreenState) {
    key(s, K::Right);
    key(s, K::Enter);
    wait(s, |s| !s.streaming && s.notice.is_some());
}
#[test]
fn tag_lifecycle_and_selector_guards() {
    let tmp = repo();
    let p = tmp.path();
    let mut s = loaded(p);
    for (k, m) in [
        (K::Char('t'), M::NONE),
        (K::F(8), M::NONE),
        (K::Char('z'), M::CONTROL),
    ] {
        s.handle(&event(k, m), true, En);
        assert!(!s.captures());
        assert_eq!(
            s.notice.as_ref().unwrap().0,
            "Selection mode: inspection only"
        );
    }
    key(&mut s, K::F(2));
    s.handle(&event(K::Enter, M::NONE), true, En);
    assert!(!s.captures());
    key(&mut s, K::Char('t'));
    type_in(&mut s, "blocked");
    s.handle(&event(K::Enter, M::NONE), true, En);
    assert!(s.worker.is_none());
    key(&mut s, K::Char('t'));
    type_in(&mut s, "release");
    key(&mut s, K::Tab);
    type_in(&mut s, "annotation");
    key(&mut s, K::Enter);
    wait(&mut s, |s| !s.streaming && s.notice.is_some());
    assert_eq!(git(p, &["tag"]), "release", "{:?}", s.notice);
    let original = git(p, &["rev-parse", "refs/tags/release"]);
    s.focus = Pane::Branches;
    s.branches_open = Some(true);
    s.branch = s
        .rows(En)
        .iter()
        .position(|row| row.key == "refs/tags/release")
        .unwrap();
    key(&mut s, K::F(8));
    assert!(matches!(s.overlay, Some(Overlay::DeleteTag(_, _, false))));
    let dialog = snapshot(&s, 140, 38, En, Tier::T3);
    assert!(dialog.contains("⚠ Delete tag") && dialog.contains("[ Cancel ]"));
    key(&mut s, K::Enter);
    assert!(!s.captures());
    assert_eq!(git(p, &["tag"]), "release");
    key(&mut s, K::F(8));
    key(&mut s, K::Right);
    s.handle(&event(K::Enter, M::NONE), true, En);
    assert_eq!(
        s.notice.as_ref().unwrap().0,
        "Selection mode: inspection only"
    );
    key(&mut s, K::F(8));
    confirm(&mut s);
    assert_eq!(git(p, &["tag"]), "");
    assert!(
        git(
            p,
            &["for-each-ref", "--format=%(objectname)", "refs/vwt/backup"]
        )
        .contains(&original)
    );
    for cancel in [true, false] {
        ctrl(&mut s, 'z');
        wait(&mut s, |s| s.captures());
        assert!(matches!(&s.overlay,Some(Overlay::UndoConfirm(id,_,false)) if !id.is_empty()));
        assert!(snapshot(&s, 140, 38, En, Tier::T3).contains("Undo operation"));
        if cancel {
            key(&mut s, K::Enter);
            assert_eq!(git(p, &["tag"]), "");
        } else {
            confirm(&mut s);
        }
    }
    assert_eq!(git(p, &["rev-parse", "refs/tags/release"]), original);
}
fn press(app: &mut WorkspaceApp, k: K, m: M) {
    let _ = shell::handle(&event(k, m), app).unwrap();
}
#[test]
fn shell_click_capture_slots_files_and_root_return() {
    let tmp = repo();
    let p = tmp.path();
    git(p, &["tag", "v1"]);
    let other = repo();
    let mut app = WorkspaceApp::new(Screen::Files, None, other.path().into(), None, true);
    app.lang = En;
    press(&mut app, K::Char('4'), M::NONE);
    assert_eq!(app.active, Screen::Log);
    app.log.load_sync_for_test(p);
    let area = Rect::new(0, 0, 140, 38);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, &mut app);
    let rows = app.log.rows(En);
    let index = rows
        .iter()
        .position(|r| r.key == "refs/heads/main")
        .unwrap();
    let r = app.log.geometry.get().rows;
    let click = Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x + 3,
        row: r.y + index as u16,
        modifiers: M::NONE,
    });
    app.help.open = true;
    let _ = shell::handle(&click, &mut app).unwrap();
    assert!(app.log.filter.branches.is_empty());
    app.help.open = false;
    press(&mut app, K::F(9), M::NONE);
    assert!(matches!(app.log.overlay, Some(Overlay::Menu(_))));
    let _ = shell::handle(&click, &mut app).unwrap();
    assert!(app.log.filter.branches.is_empty());
    press(&mut app, K::Esc, M::NONE);
    shell::draw(area, &mut b, &mut app);
    let _ = shell::handle(&click, &mut app).unwrap();
    assert_eq!(app.log.filter.branches, ["refs/heads/main"]);
    wait(&mut app.log, |s| !s.streaming);
    press(&mut app, K::Enter, M::NONE);
    assert!(app.log.filter.branches.is_empty());
    wait(&mut app.log, |s| !s.streaming && s.details().is_some());
    for k in [K::F(8), K::F(3)] {
        press(&mut app, k, M::SHIFT);
        assert!(!app.log.captures());
    }
    assert_eq!(subshell::resolve_subshell_dir(&app), p);
    press(&mut app, K::Tab, M::NONE);
    press(&mut app, K::Enter, M::NONE);
    press(&mut app, K::F(4), M::NONE);
    assert_eq!(app.active, Screen::Files);
    assert_eq!(app.files.root(0), p.join("src"));
    press(&mut app, K::Esc, M::NONE);
    assert_eq!(app.active, Screen::Log);
    app.log.filter.grep = Some("tip".into());
    press(&mut app, K::Char('k'), M::CONTROL);
    assert_eq!(app.active, Screen::Commit);
    assert_eq!(app.commit.worktree_root(), Some(p));
    app.log.filter.grep = None;
    press(&mut app, K::Backspace, M::ALT);
    assert_eq!(app.active, Screen::Log);
    assert_eq!(app.log.worktree_root(), Some(p));
    assert_eq!(app.log.filter.grep.as_deref(), Some("tip"));
}

#[test]
fn scroll_long_message_to_end_then_page_down_and_back() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    s.details_cache[0].body = "long message\n".repeat(50);
    s.focus = Pane::Details;
    let draw = |s: &LogScreenState| snapshot(s, 58, 24, En, Tier::T0);
    assert!(!draw(&s).contains("src/a"));
    key(&mut s, K::End);
    key(&mut s, K::PageDown);
    assert!(draw(&s).contains("src/a"));
    key(&mut s, K::PageUp);
    assert!(!draw(&s).contains("src/a"));
    key(&mut s, K::Home);
    assert_eq!(s.scroll, 0);
}

impl LogScreenState {
    pub(crate) fn load_sync_for_test(&mut self, root: &Path) {
        self.reset(root.to_owned());
        let replies = std::cell::RefCell::new(Vec::new());
        worker::stream(root, &self.filter, &self.cancel, &|r| {
            replies.borrow_mut().push(r);
            true
        })
        .expect("load real Git fixture");
        for r in replies.into_inner() {
            self.accept(self.query_gen, r);
        }
        self.streaming = false;
        self.details_pending = None;
        if let Some(row) = self.commits.first() {
            self.cache(
                vibe_wt::git_client::load_commit_details(root, &row.oid)
                    .expect("load real Git fixture"),
            );
        }
    }
}

#[test]
fn log_table_and_details_at_140_columns() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    let text = "feat(auth): enforce minimum token length";
    s.commits[1].subject = text.into();
    s.commits[0].author_name = "Oleg Chirukhin".into();
    s.now_epoch_secs = s.commits[0].author_timestamp + 7200;
    let d = &mut s.details_cache[0];
    d.author_name = "Oleg Chirukhin".into();
    d.author_timestamp = 0;
    let area = Rect::new(0, 0, 140, 38);
    let mut b = Buffer::empty(area);
    s.draw(
        area,
        &mut b,
        &Theme::new(PaletteName::RosePine, Tier::T3),
        En,
    );
    assert!(
        b[(107, 3)]
            .modifier
            .contains(ratatui_core::style::Modifier::BOLD)
    );
    let view = snapshot(&s, 140, 38, En, Tier::T3);
    let lines: Vec<_> = view.lines().collect();
    assert!(lines[2].contains("Commits"));
    assert!(
        lines[3]
            .chars()
            .skip(28)
            .collect::<String>()
            .starts_with("Subject")
    );
    assert!(lines[4].contains("[main wt0]"));
    assert!(lines[4].contains("Oleg Chirukhin") && lines[4].contains("2 h ago"));
    assert!(lines[5].contains("token"), "{view}");
    for bad in [
        "[redacted]",
        "[r…",
        "[HEAD]",
        "WHERE",
        "Where",
        "HEAD (1)",
        "In tags:",
        &s.commits[0].oid,
    ] {
        assert!(!view.contains(bad), "{view}");
    }
    assert!(view.contains("Oleg Chiruk… · 1970-01-01 00:00"), "{view}");
    assert!(view.contains("body line"));
    assert!(view.contains(&format!("Commit: {}", short(&s.commits[0].oid))));
    assert!(view.contains("Changed files (1)"));
    assert_eq!(s.geometry.get().rows.y, 3);
    s.branch = 1;
    assert!(s.handle_branch_click(3, 3, En));
    assert_eq!(s.branch, 0);
    assert!(!s.collapsed.is_empty());
}
#[test]
fn badges_and_location_while_streaming() {
    let tmp = repo();
    let p = tmp.path();
    git(p, &["branch", "-m", "feat/auth"]);
    for tag in ["a", "b", "c"] {
        git(p, &["tag", tag]);
    }
    let mut s = loaded(p);
    let mut refs = s.refs.take().unwrap();
    let labels = refs.by_oid.get_mut(&s.commits[0].oid).unwrap();
    for r in labels {
        if r.kind != LogRefKind::Tag {
            r.place_badge = Some("wt1".into());
        }
    }
    s.accept(s.query_gen, Reply::Refs(refs));
    s.commits[0].subject = "123456789012345678901234567890".into();
    s.commits[0].author_name = "Oleg Chirukhin".into();
    let simple = snapshot(&s, 140, 38, En, Tier::T3);
    assert!(simple.contains("[feat/auth wt1] +3 1234567890123456789…"));
    let cells = &mut s.graph_rows[1].cells;
    cells.resize(7, cells[0].clone());
    for _ in 0..3 {
        s.commits.push(s.commits[1].clone());
        s.graph_rows.push(s.graph_rows[1].clone());
    }
    let view = snapshot(&s, 140, 38, En, Tier::T3);
    assert!(view.starts_with("wt1 : feat/auth · 5 commits"), "{view}");
    assert!(
        !view.contains("Loaded:") && !view.contains(&p.file_name().unwrap().to_string_lossy()[..])
    );
    let row = view.lines().nth(4).unwrap();
    assert!(row.contains("[feat/auth wt1] +3 1234567890123…"), "{row}");
    assert!(row.contains("Oleg Chirukhin"));
    assert!(!row.contains("[HEAD]"));
    for (tier, tag, tree) in [(Tier::T3, "[◇ a]", "◇ a"), (Tier::T0, "[#a]", "# a")] {
        let wide = snapshot(&s, 180, 38, En, tier);
        let row = wide.lines().nth(4).unwrap();
        assert!(
            row.contains(&format!("[feat/auth wt1] {tag} +2 ")),
            "{wide}"
        );
        assert!(
            wide.lines()
                .any(|r| r.chars().take(24).collect::<String>().contains(tree))
        );
    }
    assert!(snapshot(&s, 140, 38, Ru, Tier::T3).contains("5 коммитов"));
    s.streaming = true;
    assert!(
        snapshot(&s, 140, 38, En, Tier::T3)
            .starts_with("wt1 : feat/auth · 5 commits · loading more")
    );
}
