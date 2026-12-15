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
        "History and folder files stay unchanged",
        "[ Copy subtree ]",
        "coming in Wave 6",
    ] {
        assert!(view.contains(text), "{view}");
    }
    press(&mut state, K::Right);
    press(&mut state, K::Char('2'));
    assert!(paint(&state, 160, 36).contains("becomes independent of old ancestors"));
    press(&mut state, K::Tab);
    press(&mut state, K::Right);
    assert_eq!(state.strategy, SubtreeModalStrategy::OwnWorkWave6);
    assert_eq!(press(&mut state, K::Enter), SubtreeModalAction::Continue);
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
        "becomes independent of old ancestors",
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
