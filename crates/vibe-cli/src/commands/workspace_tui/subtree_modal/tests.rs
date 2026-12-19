#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{SubtreeModalAction, SubtreeModalKind, SubtreeModalState, SubtreeModalStrategy};

#[test]
fn p5a3_subtree_modal_exports_exist() {
    let _ = (
        SubtreeModalKind::Copy,
        SubtreeModalStrategy::AsIs,
        std::any::type_name::<SubtreeModalState>(),
        std::any::type_name::<SubtreeModalAction>(),
    );
}

use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers};

fn press(state: &mut SubtreeModalState, key: K) -> SubtreeModalAction {
    state.handle_key(KeyEvent::new(key, KeyModifiers::NONE))
}
fn paint(state: &SubtreeModalState, width: u16, height: u16) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    state.draw(area, &mut buffer, &Theme::default());
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}
#[test]
fn copy_previews_choices_and_emits_reviewed_options() {
    let mut state = SubtreeModalState::new(
        SubtreeModalKind::Copy,
        "topic".into(),
        vec!["main".into(), "other".into()],
    );
    assert!(!state.run_hooks);
    assert_eq!(state.name_template, "{name}-copy");
    let view = paint(&state, 160, 36);
    for text in [
        "1: As is",
        "2: Accumulate",
        "History is kept as it is",
        "[ Copy subtree ]",
        "3: Own work",
    ] {
        assert!(view.contains(text), "{view}");
    }
    press(&mut state, K::Right);
    press(&mut state, K::Char('2'));
    assert!(paint(&state, 160, 36).contains("the subtree no longer depends on them."));
    press(&mut state, K::Tab);
    press(&mut state, K::Right);
    assert_eq!(state.strategy, SubtreeModalStrategy::OwnWork);
    assert!(matches!(
        press(&mut state, K::Enter),
        SubtreeModalAction::ConfirmCopy(_)
    ));
    press(&mut state, K::Char('1'));
    press(&mut state, K::Tab);
    press(&mut state, K::Char('2'));
    assert_eq!(state.name_template, "{name}-copy2");
    press(&mut state, K::Backspace);
    for _ in 0..4 {
        press(&mut state, K::Tab);
        press(&mut state, K::Char(' '));
    }
    let SubtreeModalAction::ConfirmCopy(request) = press(&mut state, K::Enter) else {
        panic!("copy confirmation missing");
    };
    assert_eq!(request.destination, "other");
    assert_eq!(request.source_label, "topic");
    assert_eq!(request.strategy, SubtreeModalStrategy::AsIs);
    assert_eq!(request.name_template, "{name}-copy");
    assert!(
        request.by_place
            && request.create_worktrees
            && request.with_uncommitted
            && request.all_living_branches
            && request.run_hooks
    );
}
#[test]
fn move_blocks_leases_and_reviews_accumulation_before_confirmation() {
    let mut state =
        SubtreeModalState::new(SubtreeModalKind::Move, "wt1".into(), vec!["wt0".into()]);
    assert!(state.descendants_together);
    state.blocked_reason = Some("wt1 has an active lease".into());
    assert_eq!(press(&mut state, K::Enter), SubtreeModalAction::Continue);
    assert!(paint(&state, 160, 36).contains("Cannot move: wt1 has an active lease"));
    state.blocked_reason = None;
    state.drops_signatures = true;
    state.external_dependents.push("dependent".into());
    state.external_merges.push("merge from outside".into());
    state.remote_notices.push("origin/topic remains".into());
    press(&mut state, K::Char('2'));
    let view = paint(&state, 160, 36);
    for text in [
        "[ Move subtree ]",
        "the subtree no longer depends on them.",
        "Rewritten commits lose their signatures",
        "External dependents: dependent",
        "External merges: merge from outside",
        "Remote: origin/topic remains",
    ] {
        assert!(view.contains(text), "{view}");
    }
    for _ in 0..3 {
        press(&mut state, K::Tab);
    }
    press(&mut state, K::Char(' '));
    let SubtreeModalAction::ConfirmMove(request) = press(&mut state, K::Enter) else {
        panic!("move confirmation missing");
    };
    assert!(request.descendants_together && request.include_external_dependents);
    assert_eq!(request.strategy, SubtreeModalStrategy::Accumulate);
    assert_eq!(request.destination, "wt0");
    assert_eq!(press(&mut state, K::Esc), SubtreeModalAction::Cancelled);
}
#[test]
fn empty_destinations_release_events_and_small_buffers_are_safe() {
    let mut state = SubtreeModalState::new(SubtreeModalKind::Copy, "topic".into(), vec![]);
    press(&mut state, K::Left);
    assert_eq!(press(&mut state, K::Enter), SubtreeModalAction::Continue);
    let mut key = KeyEvent::new(K::Char('2'), KeyModifiers::NONE);
    key.kind = KeyEventKind::Release;
    state.handle_key(key);
    assert_eq!(state.strategy, SubtreeModalStrategy::AsIs);
    for width in 0..8 {
        for height in 0..8 {
            paint(&state, width, height);
        }
    }
}
#[test]
fn designer_copy_and_move_show_inline_explanations_and_live_names() {
    for kind in [SubtreeModalKind::Copy, SubtreeModalKind::Move] {
        let mut state = SubtreeModalState::new(kind, "feat/billing".into(), vec!["main".into()]);
        state.by_place = kind == SubtreeModalKind::Copy;
        state.place_count = 3;
        state.branch_count = 3;
        state.commit_count = 3;
        state.sample_branch_names = vec![
            "feat/billing".into(),
            "feat/billing-ui".into(),
            "third".into(),
        ];
        let view = paint(&state, 120, 30);
        assert!(view.contains("3 places · 3 branches · 3 commits"), "{view}");
        assert!(!view.contains("Path:") && !view.contains("Wave 6"));
        for (radio, explanation) in [
            ("1: As is", "History is kept as it is;"),
            (
                "2: Accumulate",
                "Work of the former parents is folded into the first commit;",
            ),
            (
                "3: Own work",
                "Replays only this subtree's own commits onto the target.",
            ),
        ] {
            let lines: Vec<_> = view.lines().collect();
            let index = lines.iter().position(|l| l.contains(radio)).unwrap();
            assert!(lines[index + 1].contains(explanation), "{view}");
            assert_eq!(view.matches(explanation).count(), 1);
        }
        if kind == SubtreeModalKind::Copy {
            assert!(view.contains("the copy still builds on commits of feat/billing"));
            assert!(view.contains("feat/billing-copy, feat/billing-ui-copy, …"));
            assert!(view.contains("Name template:  [ {name}-copy"));
            state.focus = 2;
            press(&mut state, K::Char('2'));
            assert!(
                paint(&state, 120, 30).contains("feat/billing-copy2, feat/billing-ui-copy2, …")
            );
        } else {
            assert!(view.contains("Scope: this branch and its descendant branches"));
            assert!(view.contains("the subtree still builds on commits of feat/billing"));
        }
        assert!(view.contains("Options:"));
        assert!(view.contains("[ Cancel ]"));
        assert!(view.contains("Enter: confirm · Esc: cancel"), "{view}");
    }
}

#[test]
fn wrapped_names_and_notices_keep_actions_and_bottom_hints_visible() {
    for kind in [SubtreeModalKind::Copy, SubtreeModalKind::Move] {
        let name = "feat/billing-and-invoice-reconciliation-for-international-accounts";
        for notice in [
            format!(
                "origin/{name}: different or unknown cached tip; remote divergence not verified"
            ),
            // Three long words need three rows even though their total width fits two.
            format!("{name} {name} {name}"),
        ] {
            let mut state = SubtreeModalState::new(kind, name.into(), vec!["main".into()]);
            state.strategy = SubtreeModalStrategy::Accumulate;
            state.drops_signatures = true;
            state.remote_notices.push(notice.clone());
            let view = paint(&state, 120, 30);
            let body = view
                .replace("│", " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert!(body.contains("Files stay byte-identical."), "{view}");
            assert!(body.contains(&format!("Remote: {notice}")), "{view}");
            assert!(view.contains("[ Cancel ]"), "{view}");
            assert!(
                view.contains(
                    "Tab: field · ←/→: choice · Space: toggle · Enter: confirm · Esc: cancel"
                ),
                "{view}"
            );
            let bottom = view
                .lines()
                .position(|l| l.trim_start().starts_with(['└', '╰']))
                .unwrap();
            let hint = view.lines().position(|l| l.contains("Tab: field")).unwrap();
            assert!(bottom < hint && hint == 29);
        }
    }
}

#[test]
fn strategy_explanations_use_selected_and_unselected_theme_styles() {
    let mut state =
        SubtreeModalState::new(SubtreeModalKind::Copy, "topic".into(), vec!["main".into()]);
    let theme = Theme::default();
    for strategy in [
        SubtreeModalStrategy::AsIs,
        SubtreeModalStrategy::Accumulate,
        SubtreeModalStrategy::OwnWork,
    ] {
        state.strategy = strategy;
        let area = Rect::new(0, 0, 120, 30);
        let mut buf = Buffer::empty(area);
        state.draw(area, &mut buf, &theme);
        for (prefix, selected) in [
            ("History", strategy == SubtreeModalStrategy::AsIs),
            ("Work of", strategy == SubtreeModalStrategy::Accumulate),
            ("Replays", strategy == SubtreeModalStrategy::OwnWork),
        ] {
            let y = (0..30)
                .find(|&y| {
                    (0..120)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                        .contains(prefix)
                })
                .unwrap();
            assert_eq!(
                buf[(5, y)].fg,
                if selected { theme.text() } else { theme.dim() }
                    .fg
                    .unwrap()
            );
        }
    }
}
#[test]
fn p6a3_wave5_designer_polish_red_witness() {
    let mut modal = SubtreeModalState::new(
        SubtreeModalKind::Copy,
        "feat/billing".into(),
        vec!["main".into()],
    );
    modal.place_count = 1;
    modal.branch_count = 1;
    modal.commit_count = 1;
    let view = paint(&modal, 120, 30);
    assert!(view.contains("From: feat/billing\n") || view.contains("From: feat/billing "));
    assert!(
        view.contains("Scope: this worktree and its child worktrees"),
        "{view}"
    );
    assert!(
        view.contains("3: Own work"),
        "must not expose Wave 6 internal name: {view}"
    );
    assert!(
        view.contains("1 place · 1 branch · 1 commit"),
        "must use singular grammar: {view}"
    );
    assert!(
        view.contains("Options:"),
        "must group options under Options:: {view}"
    );
    assert!(
        view.contains("Include branches not open in any worktree"),
        "must clarify living branches copy: {view}"
    );
}
#[test]
fn p6b2_own_work_and_catch_up_unlocked_red_witness() {
    let mut modal = SubtreeModalState::new(
        SubtreeModalKind::Move,
        "feat/billing-ui".into(),
        vec!["main".into()],
    );
    modal.place_count = 1;
    modal.branch_count = 1;
    modal.commit_count = 1;
    press(&mut modal, K::Char('3'));
    assert_eq!(modal.strategy, SubtreeModalStrategy::OwnWork);
    let view = paint(&modal, 120, 30);
    assert!(view.contains("3: Own work"), "{view}");
    assert!(!view.contains("not available yet"), "{view}");
    assert!(view.contains("Catch up on target"), "{view}");
    let SubtreeModalAction::ConfirmMove(req) = press(&mut modal, K::Enter) else {
        panic!("expected OwnWork Move to confirm cleanly");
    };
    assert_eq!(req.strategy, SubtreeModalStrategy::OwnWork);
}

#[test]
fn catch_up_is_last_move_toggle_and_rejects_accumulate() {
    let mut modal =
        SubtreeModalState::new(SubtreeModalKind::Move, "topic".into(), vec!["main".into()]);
    assert!(!modal.catch_up);
    for _ in 0..4 {
        press(&mut modal, K::Tab);
    }
    press(&mut modal, K::Char(' '));
    assert!(modal.catch_up);
    press(&mut modal, K::Char('2'));
    assert_eq!(press(&mut modal, K::Enter), SubtreeModalAction::Continue);
    assert!(paint(&modal, 120, 30).contains("Catch up cannot be combined with Accumulate"));
    press(&mut modal, K::Char('3'));
    modal.drops_signatures = true;
    assert!(paint(&modal, 120, 30).contains("Rewritten commits lose their signatures"));
    let SubtreeModalAction::ConfirmMove(req) = press(&mut modal, K::Enter) else {
        panic!("blocked")
    };
    assert!(req.catch_up);
}

#[test]
fn move_explanations_keep_hanging_indent_and_plain_english_options() {
    let modal = SubtreeModalState::new(SubtreeModalKind::Move, "topic".into(), vec!["main".into()]);
    let view = paint(&modal, 120, 30);
    let lines: Vec<_> = view.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.contains("Work of the former parents"))
        .unwrap();
    let end = lines
        .iter()
        .position(|l| l.contains("3: Own work"))
        .unwrap();
    assert!(end > start + 1, "{view}");
    let indent = lines[start].find("Work of").unwrap();
    for line in &lines[start..end] {
        let content = line.trim_start().trim_start_matches('│');
        if !content.trim_start().starts_with('│') {
            assert_eq!(line.find(content.trim_start()).unwrap(), indent, "{view}");
        }
    }
    assert!(
        lines[start..end]
            .iter()
            .any(|line| line.contains("byte-identical.")),
        "{view}"
    );
    assert!(!view.contains("--catch-up"), "{view}");
    assert!(
        view.contains("Include external dependents — also move branches branched off this subtree"),
        "{view}"
    );
    assert!(
        view.contains("Catch up on target — replay onto latest commits of the target"),
        "{view}"
    );
}
