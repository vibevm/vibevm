#![deny(unsafe_code)]
use super::super::{Theme, UiLang, branch_tree::*, branches::BranchesState};
use super::graph::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
use std::collections::HashSet;

fn commit(id: usize, parents: &[usize]) -> GraphCommitInput {
    GraphCommitInput {
        oid: id.to_string(),
        parents: parents.iter().map(usize::to_string).collect(),
    }
}
#[test]
fn split_merge_and_root_reuse_lanes() {
    let mut g = GraphLayouter::new();
    let rows = g.push_batch(&[
        commit(0, &[1]),
        commit(1, &[2, 3]),
        commit(2, &[4]),
        commit(3, &[4]),
        commit(4, &[]),
        commit(5, &[]),
    ]);
    assert_eq!(
        rows.iter().map(|r| r.commit_lane).collect::<Vec<_>>(),
        [0, 0, 0, 1, 0, 0]
    );
    assert_eq!(rows[0].render_text(false), "●");
    assert_eq!(rows[1].render_text(false), "●─╮");
    assert_eq!(rows[2].render_text(false), "● │");
    assert_eq!(rows[3].render_text(true), "| *");
    assert_eq!(rows[4].render_text(false), "●─╯");
    assert_eq!(rows[4].lane_color, rows[2].lane_color);
    assert_eq!(rows[5].cells.len(), 1);
}
#[test]
fn octopus_and_already_tracked_parents() {
    let mut g = GraphLayouter::new();
    let rows = g.push_batch(&[
        commit(0, &[1, 2, 3]),
        commit(1, &[2, 3]),
        commit(2, &[3]),
        commit(3, &[]),
    ]);
    assert_eq!(rows[0].render_text(true), "*-+-\\");
    assert_eq!(rows[2].commit_lane, 0);
    assert_eq!(rows[3].commit_lane, 0);
    assert_eq!(g.push_batch(&[commit(4, &[])])[0].cells.len(), 1);
    g.push_batch(&[commit(0, &[1, 2, 3])]);
    g.clear();
    assert_eq!(g.push_batch(&[commit(3, &[])])[0].commit_lane, 0);
}
fn history(n: usize) -> Vec<GraphCommitInput> {
    (0..n)
        .map(|i| match i % 3 {
            0 => commit(i, &[i + 1, i + 2]),
            1 => commit(i, &[i + 2]),
            _ => commit(i, &[i + 1]),
        })
        .collect()
}
#[test]
fn batching_preserves_pending_side_lanes() {
    let input = history(600);
    let mut g = GraphLayouter::new();
    let mut split = g.push_batch(&input[..100]);
    assert!(g.push_batch(&[]).is_empty());
    split.extend(g.push_batch(&input[100..]));
    assert_eq!(split, GraphLayouter::new().push_batch(&input));
}
#[test]
fn stress_and_overflow_do_not_replace_pending_parents() {
    let mut g = GraphLayouter::new();
    let rows = g.push_batch(&history(5000));
    assert_eq!(rows.len(), 5000);
    for row in rows {
        assert!(row.cells.len() <= 5);
        assert!(
            row.render_text(true)
                .bytes()
                .all(|c| (32..=126).contains(&c))
        );
    }
    g.clear();
    let wide = g.push_batch(&[
        commit(0, &(1..=200).collect::<Vec<_>>()),
        commit(200, &[201]),
        commit(31, &[]),
        commit(1, &[]),
    ]);
    assert!(
        wide.iter()
            .all(|row| row.cells.len() <= 32 && row.cells.iter().all(|c| c.lane_color < 7))
    );
    assert!(wide[0].render_text(true).ends_with('>'));
    assert!(wide[1].render_text(true).ends_with('@'));
    assert!(wide[0].overflowed);
    assert_eq!(wide[1].commit_lane, 199);
    assert_eq!(g.push_batch(&[commit(201, &[])])[0].commit_lane, 199);
    assert_eq!(wide[2].commit_lane, 30);
    assert_eq!(wide[3].commit_lane, 0);
}
fn tree() -> BranchTreeModel {
    use BranchTreeGroup::*;
    BranchTreeModel::from_items(
        [
            (Tags, "v1"),
            (Local, "feat/auth/api"),
            (Local, "feat/auth/ui"),
            (Remote, "origin/main"),
            (Head, "main"),
        ]
        .into_iter()
        .map(|(group, label)| BranchTreeItem {
            id: format!("{group:?}/{label}"),
            group,
            label: label.into(),
            badge: None,
            delta: None,
            where_label: "abcdef".into(),
            glyph_ascii: "t",
            glyph_unicode: "○",
            needs_alignment: false,
        })
        .collect(),
    )
}
#[test]
fn paths_filter_keep_ancestors_and_fold_independently() {
    let model = tree();
    let mut folds = HashSet::new();
    let rows = model.visible_rows(&folds, "API", UiLang::En);
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3].depth, 3);
    assert!(matches!(&rows[2].kind,BranchTreeRowKind::Folder(path) if path=="feat/auth"));
    folds.insert(rows[2].key.clone());
    let folded = model.visible_rows(&folds, "auth", UiLang::Ru);
    assert_eq!(folded.len(), 3);
    assert!(folded[2].collapsed && folded[2].collapsible);
    assert_eq!(folded[2].count, 2);
    folds.clear();
    assert_eq!(model.visible_rows(&folds, "auth", UiLang::Ru).len(), 5);
    assert!(model.visible_rows(&folds, "missing", UiLang::En).is_empty());
}
fn view(buf: &Buffer) -> String {
    buf.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn shared_tree_locales_and_glyphs() {
    let area = Rect::new(0, 0, 80, 20);
    for lang in [UiLang::En, UiLang::Ru] {
        let rows = tree().visible_rows(&HashSet::new(), "", lang);
        for tier in [Tier::T0, Tier::T3] {
            let theme = Theme::new(PaletteName::RosePine, tier);
            let mut buf = Buffer::empty(area);
            draw_branch_tree(area, &mut buf, &theme, lang, "Refs", &rows, None, false);
            let text = view(&buf);
            for label in [
                "HEAD",
                lang.tr("Local", "Локальные"),
                lang.tr("Remote", "Удалённые"),
                lang.tr("Tags", "Теги"),
                "feat",
                "auth",
                "api",
                "v1",
            ] {
                assert!(text.contains(label), "{label}: {text}");
            }
            if tier == Tier::T0 {
                assert!(text.contains("t api"));
                if lang == UiLang::En {
                    assert!(text.is_ascii());
                }
            } else {
                assert!(text.contains("○ api"));
            }
        }
    }
}
#[test]
fn real_tags_are_peeled_navigable_and_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.test"]);
    git(&["commit", "--allow-empty", "--no-gpg-sign", "-m", "base"]);
    let mut state = BranchesState::new(root.into());
    assert!(state.refresh_from_repo(root));
    assert!(state.tags.is_empty());
    git(&["tag", "--no-sign", "v1"]);
    git(&["tag", "--no-sign", "-a", "v2", "-m", "release"]);
    assert!(state.refresh_from_repo(root));
    let oid = git(&["rev-parse", "HEAD"]);
    assert_eq!(state.tags.len(), 2);
    for tag in &state.tags {
        assert_eq!(tag.target_oid, oid);
        assert_eq!(tag.annotated, tag.name == "v2");
    }
    let render = |state: &BranchesState, lang| {
        let area = Rect::new(0, 0, 160, 20);
        let mut buf = Buffer::empty(area);
        state.draw(area, &mut buf, &Theme::default(), lang);
        view(&buf)
    };
    // Group counts are right-aligned in the name column.
    for (lang, label) in [(UiLang::En, "Tags"), (UiLang::Ru, "Теги")] {
        let frame = render(&state, lang);
        assert!(
            frame.chars().collect::<Vec<_>>().chunks(160).any(|line| {
                let row = line.iter().collect::<String>();
                row.split_whitespace()
                    .collect::<Vec<_>>()
                    .windows(2)
                    .any(|pair| pair == [label, "(2)"])
            }),
            "{frame}"
        );
    }
    let press = |s: &mut BranchesState, code| {
        s.handle_key(KeyEvent::new(code, KeyModifiers::NONE), false);
    };
    press(&mut state, K::Down);
    assert!(state.selected_node().is_none());
    press(&mut state, K::Enter);
    assert!(!render(&state, UiLang::En).contains("v1"));
    press(&mut state, K::Right);
    press(&mut state, K::Down);
    assert_eq!(state.selected_ref.as_ref(), Some(&state.tags[0].full_ref));
    press(&mut state, K::F(8));
    assert!(state.overlay.is_none());
    press(&mut state, K::Left);
    press(&mut state, K::Up);
    assert!(state.selected_node().is_some());
    git(&["tag", "-d", "v1", "v2"]);
    assert!(state.refresh_from_repo(root));
    assert!(state.tags.is_empty());
}

#[test]
fn g4b_frozen_log_screen_state_and_layout_exist() {
    use super::{LogAction, LogLayoutMode, LogScreenState};
    let state = LogScreenState::default();
    assert!(!state.captures());
    assert_eq!(
        LogLayoutMode::for_size(140, 38, true),
        LogLayoutMode::ThreePane
    );
    assert_eq!(
        LogLayoutMode::for_size(100, 30, false),
        LogLayoutMode::TwoPane
    );
    assert_eq!(
        LogLayoutMode::for_size(72, 24, false),
        LogLayoutMode::Stacked
    );
    assert_eq!(
        LogLayoutMode::for_size(58, 24, false),
        LogLayoutMode::OnePane
    );
    let _ = std::any::type_name::<LogAction>();
}

#[test]
fn convergence_and_split_share_horizontal_but_not_vertical_edges() {
    let input = [
        commit(0, &[2]),
        commit(1, &[2]),
        commit(2, &[3, 4]),
        commit(3, &[5]),
        commit(4, &[5]),
        commit(5, &[]),
    ];
    let rows = GraphLayouter::new().push_batch(&input);
    assert_eq!(rows[2].render_text(false), "●─┴─╮");
    assert_eq!(rows[2].render_text(true), "*-+-\\");
    assert_eq!(verify_graph_connectivity(&input, &rows), Ok(()));
    let mut broken = rows.clone();
    broken[3].cells[4] = rows[3].cells[2].clone();
    assert!(verify_graph_connectivity(&input, &broken).is_err());
    let mut broken = rows.clone();
    broken[3].cells[2] = rows[3].cells[4].clone();
    assert!(verify_graph_connectivity(&input, &broken).is_err());
    let mut broken = rows.clone();
    broken[2].cells[1].ch_ascii = ' ';
    assert!(verify_graph_connectivity(&input, &broken).is_err());
}
#[test]
fn git_topological_history_connects_in_both_tiers() {
    let tmp = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(tmp.path())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init", "-b", "main"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "user.email", "test@example.test"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["commit", "--allow-empty", "-m", "base"]);
    for branch in ["feat/auth", "feat/auth-ui", "ops/ci-cleanup"] {
        git(&["checkout", "-b", branch]);
        git(&["commit", "--allow-empty", "-m", branch]);
    }
    git(&["checkout", "main"]);
    git(&["commit", "--allow-empty", "-m", "main"]);
    git(&["merge", "--no-ff", "-m", "merge", "ops/ci-cleanup"]);
    let commits: Vec<_> = git(&[
        "log",
        "--topo-order",
        "--parents",
        "--all",
        "--pretty=format:%H %P",
    ])
    .lines()
    .map(|line| {
        let mut words = line.split_whitespace();
        GraphCommitInput {
            oid: words.next().unwrap().into(),
            parents: words.map(str::to_owned).collect(),
        }
    })
    .collect();
    let rows = GraphLayouter::new().push_batch(&commits);
    assert_eq!(verify_graph_connectivity(&commits, &rows), Ok(()));
    for (ascii, patterns) in [(false, ["│", "●─╮", "●─╯"]), (true, ["|", "*-\\", "*-/"])]
    {
        for pattern in patterns {
            assert!(
                rows.iter().any(|r| r.render_text(ascii).contains(pattern)),
                "{pattern}"
            );
        }
    }
}

#[test]
fn frozen_g5a3_log_graph_connectivity_api_witness() {
    let commits = vec![
        GraphCommitInput {
            oid: "m1".into(),
            parents: vec!["p1".into(), "p2".into()],
        },
        GraphCommitInput {
            oid: "p2".into(),
            parents: vec!["base".into()],
        },
        GraphCommitInput {
            oid: "p1".into(),
            parents: vec!["base".into()],
        },
        GraphCommitInput {
            oid: "base".into(),
            parents: vec![],
        },
    ];
    let mut layouter = GraphLayouter::new();
    let rows = layouter.push_batch(&commits);
    assert_eq!(verify_graph_connectivity(&commits, &rows), Ok(()));
}
