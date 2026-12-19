#![deny(unsafe_code)]
use super::rebase_modal::banner_with_subject;
use super::render::{fit_hint_bar, format_thousands};

#[test]
fn step0_api_surface_witness() {
    let _fit: fn(&[&str], &str, u16) -> String = fit_hint_bar;
    let _fmt: fn(usize) -> String = format_thousands;
    let _banner: fn(
        &vibe_wt::replay_core::InteractiveRebaseState,
        super::UiLang,
        Option<&str>,
    ) -> String = banner_with_subject;
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::theme::Tier;
use UiLang::En;
use tests_screen::{event, git, key, loaded, repo, snapshot};
use vibe_wt::replay_core::*;

fn view(s: &LogScreenState) -> String {
    snapshot(s, 120, 36, En, Tier::T3)
}
fn contains(text: &str, items: &[&str]) {
    for item in items {
        assert!(text.contains(item), "missing {item}: {text}");
    }
}

#[test]
fn delete_tag_modal_shows_question_oid7_undo_and_buttons() {
    let tmp = repo();
    git(tmp.path(), &["tag", "v1.1.0"]);
    let mut s = loaded(tmp.path());
    s.focus = Pane::Branches;
    s.branch = s
        .rows(En)
        .iter()
        .position(|r| r.key == "refs/tags/v1.1.0")
        .unwrap();
    key(&mut s, K::F(8));
    for (w, h) in [(120, 36), (80, 24)] {
        let text = snapshot(&s, w, h, En, Tier::T3);
        assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Cancel ]"));
        assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Cancel ]"));
        contains(
            &text,
            &[
                "⚠ Delete tag",
                &format!("Delete tag v1.1.0 ({})?", short(&s.commits[0].oid)),
                "Ctrl+Z · Undo last worktree operation",
                "[ Cancel ]",
                "[ Delete tag ]",
            ],
        );
        assert!(!text.contains("backup ref"));
    }
    key(&mut s, K::Tab);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Delete tag ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Delete tag ]"));
    assert!(view(&s).contains("[ Delete tag ]"));
    s.handle(&event(K::BackTab, M::SHIFT), false, En);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Cancel ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Cancel ]"));
    assert!(view(&s).contains("[ Cancel ]"));
}

#[test]
fn graph_never_clips_own_commit_node_at_140_and_deep_lanes() {
    for n in [4, 8, 200] {
        let mut s = loaded(repo().path());
        s.branches_open = Some(true);
        let ids: Vec<_> = (0..n).map(|i| format!("{i:040x}")).collect();
        let inputs = vec![
            GraphCommitInput {
                oid: "merge".into(),
                parents: ids.clone(),
            },
            GraphCommitInput {
                oid: ids[n - 1].clone(),
                parents: vec![],
            },
        ];
        s.graph_rows = GraphLayouter::new().push_batch(&inputs);
        assert_eq!(s.graph_rows[1].commit_lane, n - 1);
        for (tier, node, overflow) in [(Tier::T3, '●', '…'), (Tier::T0, '*', '>')] {
            let text = snapshot(&s, 140, 36, En, tier);
            for row in text.lines().skip(4).take(2) {
                let graph: String = row
                    .chars()
                    .skip(25)
                    .take(if n == 4 { 8 } else { 14 })
                    .collect();
                assert_eq!(graph.matches(node).count(), 1, "{row}");
                if n > 4 {
                    assert!(
                        graph.find(overflow).unwrap() > graph.find(node).unwrap(),
                        "{row}"
                    );
                } else {
                    assert!(!graph.contains(overflow));
                }
            }
        }
    }
}

#[test]
fn badges_visible_across_all_widths_and_t0_without_wasting_space() {
    let tmp = repo();
    for tag in ["a", "b", "c"] {
        git(tmp.path(), &["tag", tag]);
    }
    let mut s = loaded(tmp.path());
    let oid = s.commits[0].oid.clone();
    let labels = s.refs.as_mut().unwrap().by_oid.get_mut(&oid).unwrap();
    for r in labels.iter_mut().filter(|r| r.kind != LogRefKind::Tag) {
        r.place_badge = Some("wt0".into());
    }
    labels.rotate_left(2);
    for tier in [Tier::T3, Tier::T0] {
        for w in [140, 120, 100, 84, 64, 180] {
            let text = snapshot(&s, w, 36, En, tier);
            let row = text.lines().nth(4).unwrap();
            assert!(row.contains("[main wt0] "), "{row}");
            if w == 180 {
                assert!(row.contains(" +2 tip"), "{row}");
            } else {
                assert!(row.contains(" +3 tip"), "{row}");
            }
            assert!(!row.contains("+4"));
        }
    }
}

#[test]
fn n_tail_empty_filter_create_tag_menu_separators_loading() {
    let mut s = LogScreenState::default();
    assert!(view(&s).contains("No commits"));
    s.filter.grep = Some("absent".into());
    contains(&view(&s), &["No commits match the filter", "Ctrl+U: clear"]);
    let mut s = loaded(repo().path());
    key(&mut s, K::Char('t'));
    contains(
        &view(&s),
        &[
            &format!("At: {} tip", short(&s.commits[0].oid)),
            "Tab: field · Esc: cancel",
        ],
    );
    assert!(!view(&s).contains("Enter: create"));
    key(&mut s, K::Char('v'));
    assert!(view(&s).contains("Enter: create · Tab: field · Esc: cancel"));
    key(&mut s, K::Esc);
    key(&mut s, K::F(2));
    let menu = view(&s);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains(">Create tag"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains(">Create tag"));
    contains(
        &menu,
        &[
            "View  ─",
            "Tags  ─",
            "History  ─",
            "  Create tag",
            "! Delete tag",
            "! Reset branch",
            "Up/Down: select · Enter: run · Esc: close",
        ],
    );
    assert!(menu.lines().any(|r| r.contains("F8  │")));
    assert!(menu.lines().any(|r| r.contains("F3  │")));
    assert!(!menu.contains("Tab: field") && !menu.contains('|'));
    key(&mut s, K::Esc);
    s.handle(&event(K::Char('g'), M::CONTROL), false, En);
    let jump = view(&s);
    assert!(
        jump.contains("Enter: go · Esc: cancel")
            && !jump.contains("Tab: field")
            && !jump.contains('|')
    );
    key(&mut s, K::Esc);
    assert_eq!(fit_hint_bar(&["界", "xyz"], " · ", 7), "界");
    for tier in [Tier::T0, Tier::T3] {
        let text = snapshot(&s, 84, 24, En, tier);
        let bar = text.lines().last().unwrap().trim_end();
        assert!(!bar.ends_with(['·', '|']));
    }
    s.details_cache.clear();
    s.streaming = true;
    s.commits.resize(1600, s.commits[0].clone());
    s.graph_rows.resize(1600, s.graph_rows[0].clone());
    contains(&view(&s), &["1 600 commits · loading more", "Loading…"]);
    assert!(snapshot(&s, 120, 36, UiLang::Ru, Tier::T3).contains("1 600 коммитов · догрузка"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("Loading..."));
    assert_eq!(format_thousands(1002003), "1 002 003");
}

fn warn(s: &mut RewriteSafetyReport) {
    s.needs_force_push = true;
    s.pushed_refs = vec!["refs/remotes/origin/main".into()];
    s.child_branches = vec![AffectedChildBranch {
        branch: "refs/heads/child".into(),
        place_badge: Some("wt2".into()),
        worktree_path: None,
    }];
}
const PUSH: &str = "Pushed to origin/main — a force push will be needed";
const CHILD: &str = "Based on it: child (wt2) — will need alignment";
#[test]
fn reset_modal_r1_radio_warnings_and_always_visible_buttons() {
    let tmp = repo();
    let mut s = loaded(tmp.path());
    let target = s.commits[1].oid.clone();
    let Reply::Danger(mut m) = history_ops::prepare(
        tmp.path(),
        history_ops::Rewrite::Reset(target.clone()),
        None,
    )
    .unwrap() else {
        panic!()
    };
    warn(m.safety.as_mut().unwrap());
    s.overlay = Some(Overlay::HistoryDanger(m));
    tmp.close().unwrap();
    let text = snapshot(&s, 80, 24, En, Tier::T3);
    assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Cancel ]"));
    assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Cancel ]"));
    contains(
        &text,
        &[
            "⚠ Reset branch",
            &format!("Reset main to {} base?", short(&target)),
            &format!(
                "1 commit leaves the branch: {} tip",
                short(&s.commits[0].oid)
            ),
            "( ) Soft   (•) Mixed   ( ) Hard",
            PUSH,
            CHILD,
            "[ ] I understand a force push will be needed",
            "Reversible with Ctrl+Z",
            "[ Cancel ]",
            "[ Reset branch ]",
            "confirm force push above to enable",
            "Space: toggle",
        ],
    );
    key(&mut s, K::Down);
    contains(&view(&s), &["(•) Hard", "shelf for undo"]);
    key(&mut s, K::Up);
    assert!(snapshot(&s, 80, 24, En, Tier::T0).contains("(*) Mixed"));
}

#[test]
fn rebase_editor_r2_split_plan_result_dropped_cursor_and_single_bar() {
    let tmp = repo();
    let p = tmp.path();
    for name in ["two", "three"] {
        git(p, &["commit", "--allow-empty", "-qm", name]);
    }
    let mut s = loaded(p);
    let onto = s.commits[3].oid.clone();
    let Reply::Editor(mut m) =
        history_ops::prepare(p, history_ops::Rewrite::Interactive(onto.clone()), None).unwrap()
    else {
        panic!()
    };
    m.key(KeyEvent::new(K::Down, M::NONE));
    m.key(KeyEvent::new(K::Down, M::NONE));
    m.key(KeyEvent::new(K::Char('d'), M::NONE));
    let Request::PreviewRebase { plan, .. } = m.preview() else {
        panic!()
    };
    let mut preview = preview_interactive_rebase(p, &plan).unwrap();
    warn(&mut preview.safety);
    m.cached_preview = Some(preview);
    s.overlay = Some(Overlay::RebaseEditor(m));
    tmp.close().unwrap();
    for width in [80, 100, 120] {
        let text = snapshot(&s, width, 24, En, Tier::T3);
        contains(
            &text,
            &[
                &format!("Rebase main: 3 commits after {} base", short(&onto)),
                "[1] pick",
                &format!("× [3] drop {} three", short(&s.commits[0].oid)),
                "Result: 2 commits",
                "Dropped:",
                "Warnings:",
                PUSH,
                CHILD,
                "pick → reword → squash → fixup → edit → drop",
            ],
        );
        assert_eq!(
            text.lines()
                .any(|r| r.contains("Plan:") && r.contains("Result:")),
            width >= 100
        );
        assert_eq!(text.matches("Ctrl+S:").count(), 1);
        assert_eq!(text.matches("Space:").count(), 1);
        assert!(
            text.lines()
                .last()
                .unwrap()
                .contains("Space: action · Tab: preview · Ctrl+S: review and start · Esc: cancel")
        );
        assert_eq!(text.matches("Tab: preview").count(), 1);
    }
}

#[test]
fn halted_rebase_r4_strip_banner_and_step_markers() {
    let tmp = repo();
    let p = tmp.path();
    git(p, &["commit", "--allow-empty", "-qm", "top"]);
    let mut s = loaded(p);
    let steps: Vec<_> = s
        .commits
        .iter()
        .map(|c| RebaseStep {
            oid: c.oid.clone(),
            action: RebaseAction::Pick,
            new_message: None,
        })
        .collect();
    let mut state = InteractiveRebaseState {
        schema: 1,
        op_id: "demo".into(),
        branch: "feat/rebase-demo".into(),
        worktree_path: p.into(),
        onto_oid: String::new(),
        before_oid: String::new(),
        current_oid: String::new(),
        backup_ref: String::new(),
        allow_pushed: false,
        shelf_id: None,
        captured_untracked: vec![],
        shelf_restored: false,
        affected_oids: vec![],
        steps: steps[..2].to_vec(),
        next_index: 1,
        phase: RebasePhase::HaltedConflict,
        conflicted_paths: vec![],
        pending_resolution: None,
        last_message: None,
        child_branches: vec![],
        pushed_refs: vec![],
        summary: None,
    };
    for n in [2, 3] {
        state.steps = steps[..n].to_vec();
        s.accept(
            s.query_gen,
            Reply::RebaseState(
                Some(state.clone()),
                BTreeMap::from([(steps[1].oid.clone(), "tip".into())]),
                Some("wt1".into()),
            ),
        );
        let text = view(&s);
        contains(
            &text,
            &[
                "wt1 : feat/rebase-demo · rebasing",
                &format!("Rebase halted · step 2 of {n}: tip"),
            ],
        );
        assert!(
            text.lines()
                .last()
                .unwrap()
                .contains("F2: continue / abort")
        );
        if n == 3 {
            for (row, mark) in text.lines().skip(4).zip(["✓●", "!●", "·●"]) {
                assert!(row.contains(mark), "{row}");
            }
        }
    }
    state.phase = RebasePhase::HaltedEdit;
    state.next_index = 2;
    assert!(
        banner_with_subject(&state, En, None)
            .contains(&format!("for edit · step 2 of 3: {}", short(&steps[1].oid)))
    );
}
