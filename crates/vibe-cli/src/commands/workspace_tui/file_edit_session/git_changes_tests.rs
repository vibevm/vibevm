#![deny(unsafe_code)]
use super::{git_changes::LiveGitChanges, *};
use crate::commands::tree::tui::{
    settings::page_prefs::{AmbiguousWidth, PagePrefs},
    theme::{PaletteName, Tier},
    ui::editor_chrome::change_lane::{ChangeKind, ChangeProvider, caret_status_segment},
};
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
use vibe_wt::{
    config::{CommitMode, save_git_settings},
    git_client::{file_changes::file_changes, move_to_changelist},
};

pub(super) fn fixture(name: &str) -> (tempfile::TempDir, WorkspaceApp) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.org"]);
    let path = root.join(name);
    for layer in 0..3 {
        let mut text = String::new();
        for i in 0..42 {
            if i == 12 && layer > 0 {
                text.push_str("addition\n");
            }
            if (i == 22 && layer > 0) || (i == 32 && layer == 2) {
                continue;
            }
            if i == 2 && layer == 2 {
                text.push_str(&format!("modified {}\n", "x".repeat(260)));
            } else {
                text.push_str(&format!("row{i:02}\n"));
            }
        }
        fs::write(&path, text).unwrap();
        if layer < 2 {
            git(&["add", name]);
        }
        if layer == 0 {
            git(&["commit", "-qm", "base"]);
            let clean = LiveGitChanges::load(&path, false).unwrap();
            assert!(clean.is_available() && !clean.has_marks());
        }
    }
    save_git_settings(&root.join(".git"), Some(CommitMode::Changelists)).unwrap();
    let fc = file_changes(root, "wt0", name).unwrap();
    assert_eq!(fc.hunks.len(), 4);
    move_to_changelist(
        root,
        "wt0",
        "Docs",
        Some(""),
        &[],
        &[fc.hunks[1].key.clone()],
    )
    .unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, root.into(), None, true);
    app.lang = UiLang::Ru;
    app.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        root.join("prefs"),
    ));
    app.editor_prefs.page = PagePrefs::default();
    assert!(app.install_editor(Origin::Files, path, None, name.ends_with(".md"), false));
    let s = app.file_edit.as_mut().unwrap();
    let mut pos = match &s.editor {
        Source(e) => e.position(),
        Markdown(e) => e.position(),
    };
    pos.line = 12;
    s.editor.restore_position(pos);
    (d, app)
}
fn draw(app: &mut WorkspaceApp, tier: Tier) -> (Buffer, Vec<String>) {
    let area = Rect::new(0, 0, 220, 60);
    let mut buf = Buffer::empty(area);
    let theme = Theme::new(PaletteName::MisanthropicDark, tier);
    app.file_edit.as_mut().unwrap().draw_shell(
        area,
        &mut buf,
        &theme,
        app.lang,
        &app.user_keymap,
        &app.actions,
    );
    let lines = (0..area.height)
        .map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    (buf, lines)
}
fn check(app: &mut WorkspaceApp, tier: Tier, marks: [&str; 4], status: &str) {
    let (buf, lines) = draw(app, tier);
    let y = |label: &str| {
        lines
            .iter()
            .position(|l| l.contains(label))
            .unwrap_or_else(|| panic!("missing {label}: {}", lines.join("\n"))) as u16
    };
    let first = y("modified");
    let x = (0..buf.area.width)
        .find(|&x| buf[(x, first)].symbol() == marks[0])
        .unwrap_or_else(|| panic!("{}", lines[first as usize]));
    for (label, mark) in ["modified", "addition", "row21", "row31"]
        .into_iter()
        .zip(marks)
    {
        let row = y(label);
        assert_eq!(buf[(x, row)].symbol(), mark, "{}", lines[row as usize]);
    }
    assert!(y("row03") > first + 1);
    for row in first + 1..y("row03") {
        assert_ne!(buf[(x, row)].symbol(), marks[0]);
    }
    assert!(
        lines.iter().any(|l| l.contains(status)),
        "{:?}",
        &lines[lines.len() - 3..]
    );
}
#[test]
fn real_source_and_markdown_shell_marks_and_status() {
    for name in ["a.rs", "a.md"] {
        let (d, mut app) = fixture(name);
        check(
            &mut app,
            Tier::T3,
            ["▌", "┊", "D", "▁"],
            "список: Docs (неакт.) · в индексе",
        );
        check(
            &mut app,
            Tier::T0,
            ["~", "A", "D", "_"],
            "список: Docs (неакт.) | в индексе",
        );
        let mut prefs = app.editor_prefs;
        prefs.page.shell.ambiguous_width = AmbiguousWidth::Wide;
        app.apply_editor_prefs(prefs);
        check(
            &mut app,
            Tier::T3,
            ["▌", "┊", "D", "_"],
            "список: Docs (неакт.) | в индексе",
        );
        save_git_settings(&d.path().join(".git"), Some(CommitMode::Staging)).unwrap();
        let s = app.file_edit.as_mut().unwrap();
        s.refresh_git_changes();
        s.editor.contribute(|c| {
            let p = c.changes().unwrap();
            assert!(p.wide_ambiguous());
            for i in 0..42 {
                if let Some(mark) = p.line_change(i) {
                    assert!(mark.changelist.is_none());
                    let seg = caret_status_segment(&mark, UiLang::Ru);
                    assert_eq!(
                        seg.map(|s| s.label),
                        matches!(i, 12 | 22).then(|| "в индексе".to_owned())
                    );
                }
            }
        });
        check(&mut app, Tier::T3, ["▌", "▏", "D", "_"], "в индексе");
        assert!(!draw(&mut app, Tier::T3).1.join("").contains("Docs"));
    }
}
#[test]
fn dirty_keeps_changes_and_save_reloads() {
    for name in ["a.rs", "a.md"] {
        let (_d, mut app) = fixture(name);
        let _ = shell::handle(
            &Event::Key(KeyEvent::new(K::Enter, KeyModifiers::NONE)),
            &mut app,
        )
        .unwrap();
        let s = app.file_edit.as_mut().unwrap();
        assert!(s.editor.is_dirty());
        s.editor
            .contribute(|c| assert!(c.left_lanes().change && c.changes().is_some()));
        s.save(false, app.history_sink.as_ref(), app.lang).unwrap();
        s.editor.contribute(|c| {
            let p = c.changes().unwrap();
            assert!(p.line_change(22).is_none());
            assert_eq!(p.line_change(23).unwrap().kind, ChangeKind::DeletedBetween);
        });
    }
}

#[test]
fn whole_hunk_fallback_and_gap_precedence() {
    use vibe_wt::git_client::file_changes::{ChangeAvailability, ChangeKind as Kind};
    let (d, _app) = fixture("a.rs");
    let mut fc = file_changes(d.path(), "wt0", "a.rs").unwrap();
    let live = LiveGitChanges::from_file_changes(&fc, false);
    let added = live.line_change(12).unwrap();
    assert_eq!(
        caret_status_segment(&added, UiLang::Ru)
            .unwrap()
            .compact
            .as_deref(),
        Some("Docs · индекс")
    );
    assert!(!live.line_change(2).unwrap().changelist.unwrap().inactive);
    fc.hunks.truncate(2);
    for h in &mut fc.hunks {
        h.runs.clear();
    }
    fc.hunks[0].disk = 0..2;
    fc.hunks[1].kind = Kind::DeletedBetween;
    fc.hunks[1].disk = 0..0;
    let live = LiveGitChanges::from_file_changes(&fc, false);
    for line in 0..2 {
        assert_eq!(live.line_change(line).unwrap().kind, ChangeKind::Modified);
    }
    fc.hunks.remove(0);
    assert_eq!(
        LiveGitChanges::from_file_changes(&fc, false)
            .line_change(0)
            .unwrap()
            .kind,
        ChangeKind::DeletedBetween
    );
    for state in [
        ChangeAvailability::Clean,
        ChangeAvailability::BinaryOrOversize,
        ChangeAvailability::Conflicted,
        ChangeAvailability::Unavailable(String::new()),
    ] {
        fc.availability = state;
        assert!(!LiveGitChanges::from_file_changes(&fc, false).has_marks());
    }
}

#[test]
fn raw_hunks_and_overview_survive_staging() {
    use crate::commands::tree::tui::ui::editor::right_margin::MarkKind;
    let (d, _) = fixture("a.rs");
    let mut fc = file_changes(d.path(), "wt0", "a.rs").unwrap();
    fc.mode = CommitMode::Staging;
    let live = LiveGitChanges::from_file_changes(&fc, false);
    assert_eq!(live.file_changes(), Some(&fc));
    let targets = live.hunk_targets();
    assert_eq!(targets.len(), 4);
    assert!(targets.iter().all(|t| !t.summary.contains("Docs")));
    assert!(
        targets
            .iter()
            .any(|t| t.staged && t.kind == ChangeKind::Added)
    );
    assert_eq!(live.next_change_line(2, true), Some(12));
    let markers = live.overview_markers();
    assert!(!markers.is_empty());
    assert!(markers.iter().all(|m| m.kind == MarkKind::Change));
}

#[test]
fn changes_list_matches_staged_whitespace_and_aligns_numbers() {
    use super::w4_review_view_tests::*;
    let old = (1..=12)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect::<String>();
    let staged = old.replace("value_4 =", "value_4  =");
    let (d, mut a) = setup("code.rs", &old, &staged);
    run(d.path(), &["add", "code.rs"]);
    let path = d.path().join("code.rs");
    fs::write(&path, staged.replace("let value_10", "    // let value_10")).unwrap();
    assert!(a.install_editor(Origin::Files, path, None, false, false));
    session(&mut a).refresh_line_map_now();
    a.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    draw(&mut a, 120, 36);
    key(&mut a, K::F(5), KeyModifiers::NONE);
    let text = lines(&draw(&mut a, 120, 36));
    let row = |s: &str| {
        text.iter()
            .position(|r| r.contains(s))
            .unwrap_or_else(|| panic!("{}", text.join("\n")))
    };
    let first = row(" 4  W  let value_4  = 4; | в индексе");
    let second = row("10  ~  // let value_10 = 10; | вне индекса");
    assert_eq!(text[first].find("W  let"), text[second].find("~  //"));
    assert!(text[second + 1].contains("--------------------"));
    assert_eq!(row("Структура"), second + 2);
    assert_eq!(row("К строке"), second + 3);
}
