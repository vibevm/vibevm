#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp, header_coords::HeaderCoords};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::style::{Color, Modifier};
use std::fs;
use vibe_wt::{
    git_client::{CommitFileChange, LogRefDecoration},
    replay_core::*,
};

// Snapshot the Atlas baseline directly, independent of Git clocks or user config.
fn atlas() -> LogScreenState {
    let data = [
        ("0a8c383", "Keep invalid stops out of results"),
        ("30604c3", "Sort departures by time"),
        ("fb06692", "Prefer express trains"),
        ("ace0d61", "Filter inactive routes"),
        ("c744aa4", "Add city aliases"),
        ("7a76679", "Use local clock for delays"),
        ("d49982f", "Support overnight routes"),
        ("4189d6c", "Restore route selection"),
        ("85f23e1", "Show arrival times"),
        ("f670947", "Cache timetable lookups"),
        ("90d032f", "Export the station list"),
        ("36e166f", "Resolve platform numbers"),
        ("ca7e140", "Document the cache format"),
        ("9f7d6d6", "Add local map cache"),
        ("6435438", "Reject empty transfers"),
        ("d53fc22", "Validate station names"),
        ("b702d05", "Read the regional timetable"),
        ("3e9c9ac", "Bootstrap route planner"),
    ];
    let id = |i: usize| format!("{:0<40}", data[i].0);
    let mut s = LogScreenState::default();
    s.now_epoch_secs = 1798003200;
    let batch = data
        .iter()
        .enumerate()
        .map(|(i, (hash, subject))| LogCommitRow {
            oid: id(i),
            short_oid: (*hash).into(),
            parents: match i {
                4 => vec![id(9)],
                11 => vec![id(14)],
                17 => vec![],
                _ => vec![id(i + 1)],
            },
            author_name: "Alex Rivera".into(),
            author_email: String::new(),
            author_timestamp: 1795003200 - 86400 * i as i64,
            subject: (*subject).into(),
        })
        .collect();
    s.accept(0, Reply::Batch(batch));
    let mut refs = LogRefsSnapshot {
        head_oid: Some(id(0)),
        head_branch: Some("main".into()),
        by_oid: Default::default(),
        tags: vec![],
    };
    use LogRefKind::*;
    for (i, name, kind, place) in [
        (0, "HEAD", Head, Some("wt0")),
        (0, "main", LocalBranch, Some("wt0")),
        (0, "release/1.1", LocalBranch, None),
        (2, "review", LocalBranch, Some("wt3")),
        (3, "v1.0", Tag, None),
        (5, "feature/clock", LocalBranch, Some("wt1")),
        (12, "feature/maps", LocalBranch, Some("wt2")),
    ] {
        refs.by_oid
            .entry(id(i))
            .or_default()
            .push(LogRefDecoration {
                ref_name: format!("refs/{}/{name}", if kind == Tag { "tags" } else { "heads" }),
                short_name: name.into(),
                kind,
                target_oid: id(i),
                place_badge: place.map(str::to_owned),
            });
    }
    s.accept(0, Reply::Refs(refs));
    s.branch = s
        .rows(UiLang::En)
        .iter()
        .position(|r| r.key == "refs/heads/main")
        .unwrap();
    s.cache(CommitDetails {
        oid: id(0),
        parents: vec![id(1)],
        author_name: "Alex Rivera".into(),
        author_email: String::new(),
        author_timestamp: 1795003200,
        committer_name: String::new(),
        committer_email: String::new(),
        committer_timestamp: 1795003200,
        subject: data[0].1.into(),
        body: String::new(),
        files: vec![CommitFileChange {
            status: "M".into(),
            path: "changes.md".into(),
            old_path: None,
        }],
        contained_in_branches: vec!["main".into(), "release/1.1".into()],
        contained_in_tags: vec![],
    });
    s
}
fn overlay(name: &str, s: &LogScreenState, l: UiLang) -> Option<Overlay> {
    let top = &s.commits[0];
    Some(match name {
        "m1-confirm-undo" => Overlay::UndoConfirm(
            "undo".into(),
            format!("committed {} on main", short(&top.oid)),
            false,
        ),
        "m1-menu-f2" => Overlay::Menu(modals_menu::initial(s, l)),
        "m1-form-create-tag" | "m1-form-create-tag-empty" => {
            let tag = if name.ends_with("empty") {
                ""
            } else {
                "v1.0.0"
            };
            Overlay::CreateTag(
                top.oid.clone(),
                top.subject.clone(),
                [tag.into(), String::new()],
                0,
            )
        }
        "m1-list-rebase" => Overlay::RebaseEditor(rebase_modal::RebaseEditorModal::new(
            s.commits[5].oid.clone(),
            "main".into(),
            s.commits[..5]
                .iter()
                .rev()
                .map(|c| RebaseStep {
                    oid: c.oid.clone(),
                    action: RebaseAction::Pick,
                    new_message: None,
                })
                .collect(),
            s.commits[..5]
                .iter()
                .rev()
                .map(|c| c.subject.clone())
                .collect(),
        )),
        "m1-danger-reset" | "m1-message-refusal" => {
            let blocked = name.ends_with("refusal");
            let report = RewriteSafetyReport {
                head_oid: top.oid.clone(),
                current_branch: Some("main".into()),
                affected_oids: vec![top.oid.clone()],
                sibling_conflict: blocked.then(|| SiblingConflict {
                    branch: "main".into(),
                    worktree_path: "/atlas-2".into(),
                    place_badge: Some("wt2".into()),
                    reason: String::new(),
                }),
                child_branches: vec![AffectedChildBranch {
                    branch: "release/1.1".into(),
                    place_badge: None,
                    worktree_path: None,
                }],
                pushed_refs: vec![],
                needs_force_push: false,
            };
            let mut m = history_ops::HistoryDangerModal::new(
                history_ops::Rewrite::Reset(s.commits[1].oid.clone()),
                Some(report),
                None,
            );
            m.leaving
                .push(format!("{} {}", short(&top.oid), top.subject));
            Overlay::HistoryDanger(m)
        }
        _ => return None,
    })
}
fn color(c: Color, bg: bool) -> String {
    use Color::*;
    let base = if bg { 48 } else { 38 };
    let n = match c {
        Reset => return String::new(),
        Rgb(r, g, b) => return format!(";{base};2;{r};{g};{b}"),
        Indexed(i) => i,
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
    };
    format!(";{base};5;{n}")
}
fn save(buf: &Buffer, path: PathBuf) {
    let mut text = String::new();
    let mut ansi = String::new();
    for y in 0..buf.area.height {
        let mut prev = None;
        for x in 0..buf.area.width {
            let c = &buf[(x, y)];
            if prev != Some(c.style()) {
                ansi.push_str(&format!(
                    "\x1b[0{}{}",
                    color(c.fg, false),
                    color(c.bg, true)
                ));
                for (m, code) in [
                    (Modifier::BOLD, ";1"),
                    (Modifier::UNDERLINED, ";4"),
                    (Modifier::REVERSED, ";7"),
                ] {
                    if c.modifier.contains(m) {
                        ansi.push_str(code);
                    }
                }
                ansi.push('m');
                prev = Some(c.style());
            }
            text.push_str(c.symbol());
            ansi.push_str(c.symbol());
        }
        text.push('\n');
        ansi.push_str("\x1b[0m\n");
    }
    fs::write(path.with_extension("txt"), text).unwrap();
    fs::write(path.with_extension("ansi"), ansi).unwrap();
}
#[test]
#[ignore = "requires explicit VIBE_W1_CAPTURE_DIR"]
fn wave_one_frames() {
    let out = PathBuf::from(std::env::var_os("VIBE_W1_CAPTURE_DIR").unwrap());
    fs::create_dir_all(&out).unwrap();
    let mut app = WorkspaceApp::new(Screen::Log, None, "/atlas".into(), None, true);
    let coords = HeaderCoords {
        repo_name: "atlas".into(),
        place_label: "atlas".into(),
        branch: "main".into(),
        rel_path: String::new(),
    };
    let mut s = atlas();
    for name in [
        "04-log",
        "04-log-branches",
        "m1-confirm-undo",
        "m1-danger-reset",
        "m1-form-create-tag",
        "m1-form-create-tag-empty",
        "m1-list-rebase",
        "m1-menu-f2",
        "m1-message-refusal",
    ] {
        let full = name.starts_with("04") || name.ends_with("reset");
        for (w, h) in [(120, 36), (80, 24), (64, 24)] {
            if w == 64 && !full && !name.ends_with("f2") {
                continue;
            }
            for tier in [Tier::T3, Tier::T1, Tier::T0] {
                if tier == Tier::T1 && !full {
                    continue;
                }
                for (l, lang) in [(UiLang::En, "en"), (UiLang::Ru, "ru")] {
                    app.lang = l;
                    app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                    buf.set_style(buf.area, app.theme.panel());
                    app.mouse.hits.clear();
                    app.draw_chrome(Rect::new(0, 0, w, 2), &mut buf);
                    buf.set_string(
                        0,
                        0,
                        coords.format_line(tier == Tier::T0, 24),
                        app.theme.status_value(),
                    );
                    s.branches_open = Some(name.ends_with("branches"));
                    s.focus = if name.ends_with("branches") {
                        Pane::Branches
                    } else {
                        Pane::Table
                    };
                    s.overlay = overlay(name, &s, l);
                    s.draw(Rect::new(0, 2, w, h - 2), &mut buf, &app.theme, l);
                    save(&buf, out.join(format!("{name}-{w}x{h}-{tier:?}-{lang}")));
                }
            }
        }
    }
}

#[test]
fn reset_keeps_cancel_and_mode_on_narrow_russian_frames() {
    let mut s = atlas();
    s.overlay = overlay("m1-danger-reset", &s, UiLang::Ru);
    for t in [Tier::T0, Tier::T3] {
        let view = tests_screen::snapshot(&s, 64, 22, UiLang::Ru, t);
        let bar = view.lines().last().unwrap();
        assert!(
            bar.contains("Tab: режим") && bar.contains("Esc: отмена"),
            "{bar}"
        );
        assert!(!view.contains("30604c3 ?"));
    }
}

#[test]
fn tag_form_styles_follow_input_not_placeholder() {
    let mut s = atlas();
    let t = Theme::default();
    for lang in [UiLang::En, UiLang::Ru] {
        for (name, enabled) in [
            ("m1-form-create-tag", true),
            ("m1-form-create-tag-empty", false),
        ] {
            s.overlay = overlay(name, &s, lang);
            let mut b = Buffer::empty(Rect::new(0, 0, 80, 22));
            s.draw(b.area, &mut b, &t, lang);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            let style = |label: &str| {
                let (before, _) = text.split_once(label).unwrap();
                b.content[before.chars().count()].style()
            };
            let bar: String = b
                .content
                .iter()
                .rev()
                .take(80)
                .rev()
                .map(|c| c.symbol())
                .collect();
            assert_eq!(
                bar.contains(lang.tr("Enter: create", "Enter: создать")),
                enabled,
                "{bar}"
            );
            assert!(bar.contains(lang.tr("Tab: field", "Tab: поле")));
            assert!(bar.contains(lang.tr("Esc: cancel", "Esc: отмена")));
            let cancel = style(lang.tr("[ Cancel ]", "[ Отмена ]"));
            let create = style(lang.tr("[ Create ]", "[ Создать ]"));
            assert_eq!(cancel.fg, t.button_default().fg);
            if enabled {
                assert_eq!(create, cancel);
            } else {
                assert_eq!(create.fg, t.button_disabled().fg);
            }
            assert_eq!(
                text.contains(lang.tr("Enter a tag name to create", "Введите имя тега")),
                !enabled
            );
        }
    }
}

#[test]
fn undo_commit_names_the_action_and_distinct_alternative() {
    let mut s = atlas();
    for lang in [UiLang::En, UiLang::Ru] {
        s.overlay = overlay("m1-confirm-undo", &s, lang);
        let view = tests_screen::snapshot(&s, 80, 22, lang, Tier::T3);
        assert!(view.contains(lang.tr(
            "Undo the last commit on main?",
            "Отменить последний коммит в main?"
        )));
        assert!(
            view.contains(lang.tr(
                "Commit 0a8c383 \"Keep invalid stops out of results\"",
                "Коммит 0a8c383 «Keep invalid stops out of results»"
            )),
            "{view}"
        );
        assert!(!view.contains("committed"));
        if matches!(lang, UiLang::Ru) {
            assert!(!view.contains(" on "));
        }
        assert!(view.contains(lang.tr("[ Keep ]", "[ Оставить ]")));
        assert!(view.contains(lang.tr("[ Undo commit ]", "[ Отменить коммит ]")));
        assert!(!view.contains(lang.tr("[ Cancel ]", "[ Отмена ]")));
    }
}

#[test]
fn undo_localizes_journal_operations_and_hides_unknown_records() {
    let mut s = atlas();
    for (raw, expected) in [
        ("committed abcde12", "Коммит abcde12"),
        ("amended 0a8c383 on main", "Изменён коммит 0a8c383"),
        ("created tag v1 at abcde12", "Создан тег v1 (abcde12)"),
        ("deleted tag v1 (abcde12)", "Удалён тег v1 (abcde12)"),
        ("reset of main (back to abcde12)", "Сброс ветки: main"),
        ("reword of abcde12", "Изменено сообщение коммита"),
        ("revert of abcde12 on main", "Обращение изменений"),
        ("drop of 2 commits on main", "Удаление коммитов"),
        ("squash of 2 commits on main", "Объединение коммитов"),
        (
            "interactive rebase of main (back to abcde12)",
            "Интерактивное перебазирование",
        ),
        ("merged topic into main", "Слияние веток"),
        ("renamed branch a to b", "Переименование ветки"),
        ("stash drop", "Удалена запись из тайника"),
        ("internal_op foo on bar", "Последняя операция"),
    ] {
        s.overlay = Some(Overlay::UndoConfirm("id".into(), raw.into(), false));
        let view = tests_screen::snapshot(&s, 100, 24, UiLang::Ru, Tier::T3);
        assert!(view.contains(expected), "{raw}: {view}");
        assert!(!view.contains(raw.split_once(' ').unwrap().0), "{view}");
    }
    let view = tests_screen::snapshot(&s, 100, 24, UiLang::En, Tier::T3);
    assert!(view.contains("Latest operation") && !view.contains("internal_op"));
}

#[test]
fn atlas_columns_keep_whole_authors_or_yield_to_subject() {
    let mut s = atlas();
    s.branches_open = Some(false);
    let view = tests_screen::snapshot(&s, 120, 34, UiLang::En, Tier::T3);
    let panels = view.lines().find(|line| line.contains("Details")).unwrap();
    assert_eq!(panels.split_once("Details").unwrap().0.chars().count(), 80);
    let row = view.lines().find(|line| line.contains("0a8c383")).unwrap();
    assert!(
        row.contains("Alex Rivera") && row.contains("Keep invalid stops"),
        "{row}"
    );
    assert!(!view.contains("Alex Riv…"));
    for w in [80, 64] {
        let view = tests_screen::snapshot(&s, w, 22, UiLang::En, Tier::T3);
        let header = view.lines().find(|line| line.contains("Subject")).unwrap();
        assert!(
            !header.contains("Author") && header.contains("Date") && header.contains("Hash"),
            "{header}"
        );
        assert!(view.contains("f670947"));
    }
}

#[path = "tests_w2_captures.rs"]
mod comparisons;
