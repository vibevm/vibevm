#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use KeyCode::*;
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, KeyModifiers::NONE)
}
fn wait(start: Instant) {
    assert!(start.elapsed() < Duration::from_secs(12));
    std::thread::sleep(Duration::from_millis(5));
}
fn settle(d: &mut DirDiffModal) {
    let start = Instant::now();
    while d.busy() {
        d.poll();
        wait(start);
    }
}
fn pick(p: &mut RevPickerModal) -> RevPickerAction {
    let start = Instant::now();
    while p.busy() {
        let a = p.poll();
        if a != RevPickerAction::Continue {
            return a;
        }
        wait(start);
    }
    RevPickerAction::Continue
}
fn dirs() -> (tempfile::TempDir, DirDiffModal) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let left = root.join("left");
    let right = root.join("right");
    for dir in [&left, &right] {
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("same"), "same").unwrap();
    }
    fs::write(left.join("sub/new"), "new").unwrap();
    fs::write(right.join("only"), "only").unwrap();
    fs::write(left.join("changed"), "new value").unwrap();
    fs::write(right.join("changed"), "old").unwrap();
    let mut d = DirDiffModal::start(DirDiffSource::Dirs {
        left_root: left,
        right_root: right,
        left_label: "A".into(),
        right_label: "B".into(),
        method: DirCompareMethod::ThoroughSha256,
    });
    let mut env = WtEnv::empty();
    env.home = Some(root.into());
    env.config_path = Some(root.join("config.toml"));
    d.env = Some(env);
    assert!(d.busy());
    settle(&mut d);
    assert_eq!(d.counts, [4, 1, 1, 1, 1]);
    (temp, d)
}
fn render(w: u16, tier: Tier, draw: impl FnOnce(Rect, &Theme, &mut Buffer)) -> String {
    let area = Rect::new(0, 0, w, if w == 120 { 36 } else { 24 });
    let mut b = Buffer::empty(area);
    draw(area, &Theme::new(PaletteName::RosePine, tier), &mut b);
    b.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn navigation_methods_filters_and_sizes() {
    let (_temp, mut d) = dirs();
    for l in [UiLang::En, UiLang::Ru] {
        for w in [120, 84, 80, 64] {
            for tier in [Tier::T3, Tier::T1, Tier::T0] {
                let screen = render(w, tier, |a, t, b| d.draw(a, t, l, b));
                assert!(
                    screen.contains("sub/new")
                        && screen.contains(l.tr("Different: 1", "Разные: 1"))
                );
                assert!(
                    screen.contains(l.tr("Status", "Статус"))
                        && screen.contains(l.tr("3 B", "3 Б")),
                    "{screen}"
                );
                assert!(screen.contains(if tier == Tier::T0 { "!=" } else { "≠" }));
            }
        }
    }
    for (c, path) in [
        ('l', "sub/new"),
        ('r', "only"),
        ('d', "changed"),
        ('e', "same"),
    ] {
        d.handle_key(key(Char(c)));
        assert_eq!(d.visible.len(), 1);
        for code in [Enter, F(3)] {
            assert!(
                matches!(d.handle_key(key(code)),DirDiffAction::OpenFileDiff{entry,..} if entry.rel_path==path)
            );
        }
    }
    d.handle_key(key(Char('a')));
    assert_eq!(d.visible.len(), 4);
    for c in "/SUB".chars() {
        d.handle_key(key(Char(c)));
    }
    assert_eq!(d.visible.len(), 1);
    d.handle_key(key(Enter));
    assert!(!d.editing);
    d.handle_key(key(Char('/')));
    d.handle_key(key(Esc));
    assert_eq!(d.visible.len(), 4);
    d.handle_key(key(PageDown));
    assert_eq!(d.cursor, 3);
    d.handle_key(key(Home));
    assert_eq!(d.cursor, 0);
    let mut m = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: d.viewport.x,
        row: d.viewport.y + 2,
        modifiers: KeyModifiers::NONE,
    };
    d.handle_mouse(m);
    assert_eq!(d.cursor, 2);
    m.kind = MouseEventKind::ScrollUp;
    d.handle_mouse(m);
    assert_eq!(d.cursor, 0);
    for expected in [
        DirCompareMethod::Quick,
        DirCompareMethod::SizeOnly,
        DirCompareMethod::ThoroughSha256,
    ] {
        d.handle_key(key(Char('m')));
        assert!(d.busy());
        settle(&mut d);
        assert!(matches!(d.source,DirDiffSource::Dirs{method,..} if method==expected));
    }
    for code in [Esc, F(10), Char('q')] {
        assert!(matches!(d.handle_key(key(code)), DirDiffAction::Close));
    }
}
#[test]
fn create_overwrite_and_undo() {
    let (temp, mut d) = dirs();
    d.handle_key(key(Char('l')));
    d.handle_key(key(F(5)));
    settle(&mut d);
    assert_eq!(fs::read(temp.path().join("right/sub/new")).unwrap(), b"new");
    assert!(d.visible.is_empty());
    d.handle_key(key(Char('d')));
    d.handle_key(key(Char('>')));
    settle(&mut d);
    let file = temp.path().join("right/changed");
    assert_eq!(fs::read(&file).unwrap(), b"new value");
    assert_eq!(d.receipts().len(), 1);
    assert!(
        render(64, Tier::T0, |a, t, b| d.draw(a, t, UiLang::En, b))
            .contains("Undo via Local History")
    );
    vibe_wt::git_client::undo_reversible_revert(
        &temp.path().join("right"),
        d.env.as_ref().unwrap(),
        &d.receipts()[0],
    )
    .unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"old");
}
#[test]
fn marked_sync_and_missing_side() {
    let (temp, mut d) = dirs();
    for c in ['l', 'd'] {
        d.handle_key(key(Char(c)));
        d.handle_key(key(Char(' ')));
    }
    assert_eq!(d.marks.len(), 2);
    d.handle_key(key(Char('s')));
    settle(&mut d);
    assert_eq!(d.counts, [4, 0, 1, 0, 3]);
    assert_eq!(d.receipts().len(), 1);
    d.handle_key(key(Char('r')));
    d.handle_key(key(F(5)));
    settle(&mut d);
    assert!(matches!(d.problem, Some(dir_diff::Problem::Copy(_))));
    assert!(temp.path().join("right/only").exists());
    d.handle_key(key(Esc));
    d.handle_key(key(Char('<')));
    settle(&mut d);
    assert!(temp.path().join("left/only").exists());
}
#[test]
fn disabled_history_refuses_overwrite() {
    let (temp, mut d) = dirs();
    fs::write(
        temp.path().join("config.toml"),
        "[history]\nenabled = false\n",
    )
    .unwrap();
    d.handle_key(key(F(5)));
    settle(&mut d);
    assert!(matches!(d.problem, Some(dir_diff::Problem::Copy(_))));
    assert_eq!(fs::read(temp.path().join("right/changed")).unwrap(), b"old");
    assert!(
        render(64, Tier::T0, |a, t, b| d.draw(a, t, UiLang::Ru, b))
            .contains("Копирование остановлено")
    );
}
fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(path)
        .args([
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git(root, &["init", "-b", "main"]);
    for value in ["first", "second"] {
        fs::write(root.join("tracked"), value).unwrap();
        git(root, &["add", "tracked"]);
        git(root, &["commit", "-m", value]);
    }
    git(root, &["branch", "feature"]);
    git(root, &["tag", "v1", "HEAD~1"]);
    tmp
}
#[test]
fn revision_read_only_and_restore() {
    let tmp = repo();
    let root = tmp.path();
    let mut d = DirDiffModal::start(DirDiffSource::RevisionVsWorktree {
        worktree_root: root.into(),
        rev: "HEAD~1".into(),
        rev_label: "previous".into(),
        rel_dir_prefix: None,
        include_untracked: true,
    });
    let mut env = WtEnv::empty();
    env.home = Some(root.into());
    d.env = Some(env);
    settle(&mut d);
    assert_eq!(d.counts, [1, 0, 0, 1, 0]);
    assert!(matches!(
        d.handle_key(key(F(3))),
        DirDiffAction::OpenFileDiff {
            source: DirDiffSource::RevisionVsWorktree { .. },
            ..
        }
    ));
    for k in [key(Char('<')), KeyEvent::new(F(5), KeyModifiers::SHIFT)] {
        d.handle_key(k);
        assert!(matches!(d.problem, Some(dir_diff::Problem::ReadOnly)));
        assert!(render(64, Tier::T0, |a, t, b| d.draw(a, t, UiLang::En, b)).contains("read-only"));
        d.handle_key(key(Esc));
    }
    d.handle_key(key(F(5)));
    settle(&mut d);
    assert_eq!(fs::read(root.join("tracked")).unwrap(), b"first");
    assert_eq!(d.receipts().len(), 1);
}
#[test]
fn ref_picker_filters_resolves_and_recovers() {
    let tmp = repo();
    let root = tmp.path();
    for (mode, query, label, rev) in [
        (RevPickerMode::Branch, "main", "main", "HEAD"),
        (RevPickerMode::Branch, "feat", "feature", "HEAD"),
        (RevPickerMode::Revision, "HEAD~1", "HEAD~1", "HEAD~1"),
        (RevPickerMode::Revision, "v1", "v1", "HEAD~1"),
    ] {
        let mut p = RevPickerModal::start(root.into(), mode);
        pick(&mut p);
        for c in query.chars() {
            p.handle_key(key(Char(c)));
        }
        for l in [UiLang::En, UiLang::Ru] {
            for tier in [Tier::T0, Tier::T3] {
                let screen = render(64, tier, |a, t, b| p.draw(a, t, l, b));
                assert!(screen.contains(label), "{screen}");
                if label == "main" {
                    assert!(
                        screen.contains(l.tr("main (current)", "main (текущая)")),
                        "{screen}"
                    );
                    assert!(
                        screen.contains(if tier == Tier::T0 {
                            "Up/Down:"
                        } else {
                            "↑/↓:"
                        }),
                        "{screen}"
                    );
                }
            }
        }
        p.handle_key(key(Enter));
        assert_eq!(
            pick(&mut p),
            RevPickerAction::Selected {
                rev: git(root, &["rev-parse", rev]),
                label: label.into()
            }
        );
    }
    let mut p = RevPickerModal::start(root.into(), RevPickerMode::Revision);
    pick(&mut p);
    for c in "missing-ref".chars() {
        p.handle_key(key(Char(c)));
    }
    p.handle_key(key(Enter));
    assert_eq!(pick(&mut p), RevPickerAction::Continue);
    assert!(p.error.is_some());
    assert!(render(64, Tier::T0, |a, t, b| p.draw(a, t, UiLang::Ru, b)).contains("Не удалось"));
    assert_eq!(p.handle_key(key(Esc)), RevPickerAction::Cancelled);
}

#[test]
fn live_keymap_drives_input_and_footer() {
    let (_temp, mut d) = dirs();
    let mut map = vibe_actions::Keymap::new();
    let addr = vibe_actions::ActionAddr::new("vibe.files.compare", "open.diff").unwrap();
    let binding = &dir_diff::DEFAULTS.bindings_for(&addr)[0];
    map.bind(
        vibe_actions::parse_chord("F12").unwrap(),
        addr,
        binding.params.clone(),
        binding.weight,
    );
    assert!(matches!(
        d.handle_key_with_map(key(F(3)), &map),
        DirDiffAction::Continue
    ));
    assert!(matches!(
        d.handle_key_with_map(key(F(12)), &map),
        DirDiffAction::OpenFileDiff { .. }
    ));
    let screen = render(80, Tier::T3, |a, t, b| {
        d.draw_with_map(a, t, UiLang::En, b, &map)
    });
    assert!(screen.contains("F12"));
}
