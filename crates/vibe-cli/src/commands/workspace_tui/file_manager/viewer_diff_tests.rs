#![deny(unsafe_code)]
use super::*;
fn fixture(a: &str, b: &str) -> (tempfile::TempDir, PairViewer) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let left = root.join("left.rs");
    let right = root.join("right.rs");
    fs::write(&left, a).unwrap();
    fs::write(&right, b).unwrap();
    let mut d = PairViewer::start_pair(
        DiffSideSpec::File(left),
        DiffSideSpec::File(right),
        DiffPrefs {
            view_mode: DiffViewMode::Unified,
            ..Default::default()
        },
    );
    assert!(d.busy());
    d.env = WtEnv::empty();
    d.env.xdg_data_home = Some(root.join("history"));
    d.env.config_path = Some(root.join("prefs.toml"));
    fs::write(root.join("prefs.toml"), "[history]\nenabled = true\n").unwrap();
    d.wait_ready();
    (dir, d)
}
fn press(d: &mut PairViewer, k: K) {
    d.handle_key(KeyEvent::new(k, M::NONE));
}
fn paint(d: &PairViewer, width: u16) -> String {
    let a = Rect::new(0, 0, width, 24);
    let mut b = Buffer::empty(a);
    d.draw(
        a,
        &mut b,
        &Theme::default(),
        &mut HitMap::default(),
        UiLang::En,
    );
    b.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn t0_summary_is_ascii() {
    use crate::commands::tree::tui::theme::PaletteName;
    let (_dir, d) = fixture("old", "new");
    let a = Rect::new(0, 0, 120, 24);
    let mut b = Buffer::empty(a);
    let t = Theme::new(PaletteName::RosePine, Tier::T0);
    d.draw(a, &mut b, &t, &mut HitMap::default(), UiLang::En);
    let row = |y| (0..a.width).map(|x| b[(x, y)].symbol()).collect::<String>();
    let summary = row(1);
    assert!(
        summary.is_ascii()
            && summary.contains(" | words: highlighted | whitespace: exact | context: 3 lines")
    );
    assert!(row(a.height - 1).contains("! revert file"));
}
#[test]
fn async_limits() {
    let (_dir, mut d) = fixture("a", &"b".repeat(DEFAULT_DIFF_MAX_BYTES + 1));
    assert!(matches!(
        d.view.borrow().source(),
        DiffLimitState::TooLarge {
            hard_capped: false,
            ..
        }
    ));
    press(&mut d, K::Enter);
    d.wait_ready();
    assert!(d.view.borrow().document().is_some());
}
#[test]
fn navigation_modes_folds_and_edit() {
    let common = "common\n".repeat(30);
    let (dir, mut d) = fixture(&format!("a\n{common}x"), &format!("b\n{common}y"));
    paint(&d, 80);
    press(&mut d, K::Char('v'));
    assert!(paint(&d, 80).contains("needs 80 cols"));
    paint(&d, 120);
    press(&mut d, K::Char('v'));
    assert!(d.view.borrow().layout.split());
    press(&mut d, K::Char('w'));
    assert!(!d.view.borrow().prefs.word_diff);
    press(&mut d, K::Char(']'));
    assert!(d.top_for_test() > 0);
    press(&mut d, K::Char('['));
    assert_eq!(d.top_for_test(), 0);
    press(&mut d, K::Char('e'));
    assert_eq!(d.take_edit(), Some((dir.path().join("right.rs"), Some(1))));
    let n = d.view.borrow().projection.rows.len();
    let fold = d
        .view
        .borrow()
        .projection
        .rows
        .iter()
        .position(|r| matches!(r, DiffRow::Fold { .. }))
        .unwrap();
    d.view.get_mut().cursor = fold;
    press(&mut d, K::Char('z'));
    assert!(d.view.borrow().projection.rows.len() > n);
    press(&mut d, K::Char('W'));
    d.wait_ready();
    assert_eq!(d.view.borrow().prefs.whitespace, WhitespaceMode::Trailing);
}
#[test]
fn disabled_history_requires_explicit_consent() {
    let (dir, mut d) = fixture("a", "b");
    fs::write(dir.path().join("prefs.toml"), "[history]\nenabled=false\n").unwrap();
    let path = dir.path().join("right.rs");
    for k in [K::Char('u'), K::F(8)] {
        press(&mut d, k);
        assert_eq!(d.prompt.as_ref().unwrap().kind, ModalKind::Danger);
        press(&mut d, K::Enter);
        assert_eq!(fs::read(&path).unwrap(), b"b");
    }
    press(&mut d, K::Down);
    press(&mut d, K::Char('U'));
    assert_eq!(d.prompt.as_ref().unwrap().kind, ModalKind::Danger);
    press(&mut d, K::Tab);
    press(&mut d, K::Enter);
    d.wait_ready();
    assert_eq!(fs::read(path).unwrap(), b"a");
}
#[test]
fn failed_capture_preserves_file() {
    let (dir, mut d) = fixture("a", "b");
    fs::write(dir.path().join("history"), "occupied").unwrap();
    press(&mut d, K::Char('u'));
    assert_eq!(d.prompt.as_ref().unwrap().kind, ModalKind::Message);
    assert!(paint(&d, 120).contains("[ Close ]"));
    assert_eq!(fs::read(dir.path().join("right.rs")).unwrap(), b"b");
}
#[test]
fn reversible_line_and_whole_file() {
    let (dir, mut d) = fixture("a\r\nb", "c\r\nd");
    let path = dir.path().join("right.rs");
    press(&mut d, K::Down);
    press(&mut d, K::Char('U'));
    d.wait_ready();
    assert_eq!(fs::read(&path).unwrap(), b"a\r\nd");
    assert!(dir.path().join("history").is_dir());
    press(&mut d, K::F(8));
    assert_eq!(d.prompt.as_ref().unwrap().kind, ModalKind::Danger);
    press(&mut d, K::Tab);
    press(&mut d, K::Enter);
    d.wait_ready();
    assert_eq!(fs::read(path).unwrap(), b"a\r\nb");
}

#[test]
fn revision_pair_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    for value in ["before", "after"] {
        fs::write(root.join("file.rs"), value).unwrap();
        git(&["add", "file.rs"]);
        git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            value,
        ]);
    }
    let rev = |name: &str| DiffSideSpec::Revision {
        worktree_root: root.into(),
        rev: name.into(),
        rel_path: "file.rs".into(),
        label: name.into(),
    };
    let mut d = PairViewer::start_pair(rev("HEAD~1"), rev("HEAD"), Default::default());
    d.wait_ready();
    assert!(d.view.borrow().document().is_some());
    for k in [K::Char('e'), K::Char('u'), K::F(8)] {
        press(&mut d, k);
        assert!(d.prompt.is_none() && d.take_edit().is_none() && d.notice.is_some());
    }
}

#[test]
fn saved_diff_word_wrap_changes_pair_output() {
    use crate::commands::tree::tui::settings::ui_prefs::read_diff_prefs;
    use vibe_settings::{
        agents::{self, Writer, save_setting},
        loader::{Layer, LayeredRaw, load_layer},
        resolver,
        schema::Schema,
    };
    let mut schema = Schema::new();
    agents::register(&mut schema).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    for wrap in [false, true] {
        save_setting(
            &path,
            Layer::L1,
            Writer::InteractiveTui,
            "agents.editor.diff_word_wrap",
            wrap.into(),
        )
        .unwrap();
        let raw = LayeredRaw {
            l1: load_layer(&path).unwrap(),
            ..Default::default()
        };
        let prefs = read_diff_prefs(&resolver::resolve(
            raw,
            &schema,
            Default::default(),
            Default::default(),
        ));
        for mode in [DiffViewMode::Unified, DiffViewMode::SideBySide] {
            let side = |s: String| DiffSideSpec::Snapshot {
                label: "line".into(),
                bytes: s.into_bytes().into(),
            };
            let mut viewer = PairViewer::start_pair(
                side("old".into()),
                side(format!("{}TAIL", "x".repeat(125))),
                DiffPrefs {
                    view_mode: mode,
                    ..prefs
                },
            );
            viewer.wait_ready();
            let painted = paint(&viewer, 100);
            assert_eq!(painted.contains("TAIL"), wrap, "{painted}");
        }
    }
}

#[cfg(unix)]
#[test]
fn literal_links_include_dangling_targets_and_are_read_only() -> Result<()> {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir()?;
    let file = |name| dir.path().join(name);
    fs::write(file("live"), "not the target name")?;
    symlink("live", file("left"))?;
    symlink(r"missing\name", file("right"))?;
    let viewer = PairViewer::open(&file("left"), &file("right"))?;
    let view = viewer.view.borrow();
    let doc = view.document().unwrap();
    assert_eq!(doc.old[0].text, "symlink -> live");
    assert_eq!(doc.new[0].text, r"symlink -> missing\name");
    assert!(!viewer.writable);
    Ok(())
}

#[test]
fn lfs_summary_and_hard_cap() {
    let oid = "a".repeat(64);
    let pointer =
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 123456\n");
    let (dir, mut viewer) = fixture("", &pointer);
    assert!(
        matches!(viewer.view.borrow().summary.as_ref(), Some(ComparisonSummary::Lfs([None,Some(p)])) if p.oid == oid && p.size == 123456)
    );
    let summary = paint(&viewer, 100);
    assert!(summary.contains(&oid) && summary.contains("size: 123456"));
    assert!(matches!(
        compare_blobs(
            b"",
            pointer.replace(&oid, "bad").as_bytes(),
            WhitespaceMode::None,
            false
        ),
        DiffLimitState::Ready(_)
    ));
    assert_eq!(HARD_DIFF_MAX_BYTES, 10_485_760);
    fs::File::create(dir.path().join("right.rs"))
        .unwrap()
        .set_len(10_485_761)
        .unwrap();
    viewer.reload();
    viewer.wait_ready();
    assert!(matches!(
        viewer.view.borrow().source(),
        DiffLimitState::TooLarge {
            hard_capped: true,
            ..
        }
    ));
    assert!(paint(&viewer, 100).contains("10 MiB"));
}

#[test]
fn comparison_distinguishes_unborn_invalid_and_ready_empty() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let run = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    run(&["init", "-qb", "main"]);
    let rev = |name: &str| DiffSideSpec::Revision {
        worktree_root: root.into(),
        rev: name.into(),
        rel_path: "file".into(),
        label: name.into(),
    };
    let check = |base: &str, expected: ComparisonSummary| -> Result<()> {
        let data = load(&[rev(base), rev("HEAD")], Default::default(), false)?;
        assert_eq!(data.view.summary.as_ref(), Some(&expected));
        assert_ne!(expected.message(UiLang::En), expected.message(UiLang::Ru));
        assert!(!data.writable);
        Ok(())
    };
    check("main", ComparisonSummary::UnbornHead)?;
    run(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "--no-gpg-sign",
        "--allow-empty",
        "-qm",
        "base",
    ]);
    check("missing", ComparisonSummary::InvalidBase("missing".into()))?;
    assert!(load(&[rev("main"), rev("HEAD")], Default::default(), false).is_err());
    run(&["checkout", "-q", "--orphan", "fresh"]);
    check("refs/heads/main", ComparisonSummary::ReadyEmpty)
}
