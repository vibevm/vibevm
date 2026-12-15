//! Wave 2A SlotEngine core witnesses (B5, Finder clamping, marks, actions, history).
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::columns::plan_columns;
use super::{B5Violation, DualSlotState, SlotKind};
use ratatui_core::layout::Rect;
use std::path::PathBuf;

#[test]
fn action_menu_overflow_indicates_scroll_and_reveals_last_action() {
    use super::actions::{ActionContext, draw_action_menu, resolve_actions};
    use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
    use ratatui_core::buffer::Buffer;
    let context = ActionContext::default();
    let area = Rect::new(0, 0, 120, 26);
    for selected in [0, resolve_actions(context).len() - 1] {
        let mut buf = Buffer::empty(area);
        draw_action_menu(
            area,
            &mut buf,
            &Theme::default(),
            UiLang::En,
            "Actions",
            context,
            selected,
        );
        let text: String = (0..26)
            .map(|y| (0..120).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        assert!(
            text.contains("more") && text.contains("↑↓ scroll"),
            "{text}"
        );
        if selected == 0 {
            assert!(!text.contains("Ctrl+\\"), "{text}");
        } else {
            assert!(text.contains("Ctrl+\\"), "{text}");
        }
    }
}

#[test]
fn p2a_step0_slot_engine_red() {
    let mut state = DualSlotState::for_worktrees(
        PathBuf::from("/repo/.git"),
        "repo".into(),
        PathBuf::from("/repo"),
    );
    assert_eq!(
        state.set_slot_kind(0, SlotKind::Files),
        Err(B5Violation::DualFilesForbiddenOutsideFilesTab)
    );
    let plan_80 = plan_columns(Rect::new(0, 0, 80, 24), 3, 0);
    assert!(plan_80.dual_pane);
    assert_eq!(plan_80.requested_columns, 3);
    assert_eq!(plan_80.effective_columns, 2);
    assert!(plan_80.clamped);
}

fn directory(path: &str) -> super::SlotRootAnchor {
    super::SlotRootAnchor::Directory { path: path.into() }
}

#[test]
fn layout_exact_geometry_and_fallback() {
    for (width, height, widths, right_width) in [
        (120, 30, vec![26, 26, 28], 40),
        (100, 30, vec![22, 22, 22], 34),
        (80, 24, vec![26, 27], 27),
        (64, 24, vec![32], 32),
    ] {
        let area = Rect::new(4, 2, width, height);
        let plan = plan_columns(area, 3, 0);
        assert!(plan.dual_pane);
        assert_eq!(plan.requested_columns, 3);
        assert_eq!(usize::from(plan.effective_columns), widths.len());
        assert_eq!(plan.clamped, widths.len() < 3);
        let mut x = area.x;
        for (rect, width) in plan.left_columns.iter().zip(widths) {
            assert_eq!(*rect, Rect::new(x, 2, width, height));
            assert!(rect.width >= super::columns::MIN_COLUMN_WIDTH);
            x += width;
        }
        assert_eq!(plan.right_rect, Some(Rect::new(x, 2, right_width, height)));
        assert_eq!(x + right_width, area.right());
    }
    let mut state = DualSlotState::for_files("/left".into(), "/right".into());
    let area = Rect::new(3, 4, 60, 24);
    let left = plan_columns(area, state.tree_columns, state.focus);
    assert!(!left.dual_pane);
    assert_eq!(left.left_columns, vec![area]);
    assert_eq!(left.right_rect, None);
    assert_eq!((left.requested_columns, left.effective_columns), (2, 1));
    assert!(left.clamped);
    state.toggle_focus();
    let right = plan_columns(area, state.tree_columns, state.focus);
    assert!(right.left_columns.is_empty());
    assert_eq!(right.right_rect, Some(area));
    assert_eq!(state.tree_columns, 2);
    assert_eq!(state.active_root_anchor(), &directory("/right"));
    state.toggle_focus();
    assert_eq!(state.focus, 0);
}

#[test]
fn layout_column_limits_and_rounding() {
    use super::columns::adjust_tree_columns;
    for (requested, expected) in [(0, 1), (1, 1), (2, 2), (3, 3), (255, 3)] {
        let plan = plan_columns(Rect::new(0, 0, 120, 30), requested, 0);
        assert_eq!(plan.requested_columns, expected);
        assert_eq!(plan.effective_columns, expected);
    }
    assert_eq!(adjust_tree_columns(1, -1), 1);
    assert_eq!(adjust_tree_columns(2, 1), 3);
    assert_eq!(adjust_tree_columns(3, 1), 3);
    assert_eq!(adjust_tree_columns(3, -1), 2);
    assert_eq!(adjust_tree_columns(2, -128), 1);
    assert_eq!(adjust_tree_columns(2, 127), 3);
    for width in 64..=160 {
        for requested in 1..=3 {
            let plan = plan_columns(Rect::new(0, 0, width, 24), requested, 0);
            assert!(plan.left_columns.iter().all(|r| r.width >= 22));
            let left: u16 = plan.left_columns.iter().map(|r| r.width).sum();
            let expected = if plan.effective_columns == 1 {
                width / 2
            } else {
                width * 2 / 3
            };
            assert_eq!(left, expected);
            assert_eq!(left + plan.right_rect.unwrap().width, width);
        }
    }
    assert!(!plan_columns(Rect::default(), 1, 0).clamped);
    assert_eq!(
        plan_columns(Rect::new(0, 0, u16::MAX, 1), 3, 0).effective_columns,
        3
    );
}

#[test]
fn finder_chain_slides_and_marks_only_the_selected_sibling() {
    use super::columns::build_sliding_chain;
    for depth in 1..=5 {
        let chain: Vec<_> = (0..depth).collect();
        for visible in [2, 3] {
            let cols = build_sliding_chain(&chain, |d| vec![d + 100, d, d + 200], visible);
            assert_eq!(cols.len(), depth.min(visible));
            for (offset, col) in cols.iter().enumerate() {
                assert_eq!(col.depth, depth.saturating_sub(visible) + offset);
                assert_eq!(
                    col.entries.iter().map(|e| e.in_chain).collect::<Vec<_>>(),
                    vec![false, true, false]
                );
                assert_eq!(col.entries[1].id, chain[col.depth]);
            }
        }
    }
    assert!(build_sliding_chain::<usize>(&[], |_| panic!("no hidden reads"), 3).is_empty());
    assert!(build_sliding_chain(&[1], |_| panic!("no visible columns"), 0).is_empty());
}

#[test]
fn b5_rejects_both_directions_and_cycle_skips_files() {
    use super::SlotTabHost;
    for mut state in [
        DualSlotState::for_worktrees("/git".into(), "repo".into(), "/repo".into()),
        DualSlotState::for_branches("/git".into(), "repo".into()),
    ] {
        state.set_slot_kind(1, SlotKind::Files).unwrap();
        let before = state.clone();
        assert_eq!(
            state.set_slot_kind(0, SlotKind::Files),
            Err(B5Violation::DualFilesForbiddenOutsideFilesTab)
        );
        assert_eq!(state, before);
        state.set_slot_kind(0, SlotKind::Branches).unwrap();
        state.cycle_slot_kind(0);
        assert_eq!(state.left.kind, SlotKind::Changes);
        state.swap_slots();
        assert_eq!(state.focus, 1);
        assert_eq!(state.left.kind, SlotKind::Files);
        assert!(state.set_slot_kind(1, SlotKind::Files).is_err());
        state.set_slot_kind(1, SlotKind::Branches).unwrap();
        state.cycle_slot_kind(1);
        assert_eq!(state.right.kind, SlotKind::Changes);
        assert_ne!(state.host, SlotTabHost::Files);
    }
    let mut files = DualSlotState::for_files("/a".into(), "/b".into());
    files.set_slot_kind(0, SlotKind::Branches).unwrap();
    files.cycle_slot_kind(0);
    assert_eq!(
        (files.left.kind, files.right.kind),
        (SlotKind::Files, SlotKind::Files)
    );
    files.swap_slots();
    assert_eq!(files.active_root_anchor(), &directory("/a"));
    assert_eq!(files.left.root_anchor, directory("/b"));
    files.quick_preview = true;
    assert_eq!(files.right_mode(), super::RightSlotMode::QuickPreview);
    files.quick_preview = false;
    assert_eq!(
        files.right_mode(),
        super::RightSlotMode::Provider(SlotKind::Files)
    );
}

#[test]
fn anchors_change_on_navigation_not_cursor_or_view_changes() {
    use super::{SlotRootAnchor, SlotState};
    let root = SlotRootAnchor::RepoRoot {
        common_dir: "/git".into(),
        repo_name: "repo".into(),
    };
    let place = SlotRootAnchor::PlaceNode {
        common_dir: "/git".into(),
        place_id: "wt1".into(),
        place_label: "work".into(),
        branch: Some("feature".into()),
        path: "/work".into(),
    };
    let branch = SlotRootAnchor::BranchNode {
        common_dir: "/git".into(),
        full_ref: "refs/heads/feature".into(),
        name: "feature".into(),
    };
    let mut slot = SlotState::new(SlotKind::Places, root.clone());
    slot.cursor = Some("wt1".into());
    slot.view_mode = slot.view_mode.next();
    assert_eq!(slot.root_anchor, root);
    slot.enter_node(place.clone());
    assert_eq!(slot.cursor, None);
    assert_eq!(slot.root_anchor, place);
    slot.enter_node(branch.clone());
    assert!(slot.history_back());
    assert_eq!(slot.root_anchor, place);
    assert!(slot.history_forward());
    assert_eq!(slot.root_anchor, branch);
    assert!(!slot.history_forward());
    slot.go_up(root.clone());
    assert_eq!(slot.root_anchor, root);
}

#[test]
fn link_preserves_relative_directory_unlinks_and_relinks() {
    use std::path::Path;
    let mut state = DualSlotState::for_worktrees("/git".into(), "repo".into(), "/a".into());
    assert!(state.link.linked);
    state
        .link
        .manual_navigation(Path::new("/a"), Path::new("/a"), Path::new("/a/src/deep"));
    assert!(state.link.linked);
    assert_eq!(state.link.relative_subdir, Path::new("src/deep"));
    assert_eq!(
        state
            .link
            .follow_place(Path::new("/b"), |p| p == Path::new("/b/src/deep")),
        Some("/b/src/deep".into())
    );
    assert_eq!(
        state.link.follow_place(Path::new("/c"), |_| false),
        Some("/c".into())
    );
    assert!(state.link.relative_subdir.as_os_str().is_empty());
    state
        .link
        .manual_navigation(Path::new("/c"), Path::new("/d"), Path::new("/d/lib"));
    assert!(!state.link.linked);
    assert_eq!(
        state
            .link
            .follow_place(Path::new("/e"), |_| panic!("unlinked")),
        None
    );
    state.link.relink();
    assert_eq!(
        state.link.follow_place(Path::new("/e"), |_| true),
        Some("/e/lib".into())
    );
    state.link.relative_subdir = "../escape".into();
    assert_eq!(
        state
            .link
            .follow_place(Path::new("/safe"), |_| panic!("invalid relative path")),
        Some("/safe".into())
    );
}

#[test]
fn marks_survive_navigation_and_support_glob_range_and_inversion() {
    let mut state = DualSlotState::for_files("/a".into(), "/b".into());
    state.marks.toggle("retained");
    state.left.enter_node(directory("/a/deep"));
    state.left.view_mode = state.left.view_mode.next();
    state.cycle_slot_kind(0);
    assert!(state.marks.ids().contains("retained"));
    let candidates = [("one", "one.rs"), ("two", "two.rs"), ("three", "т.md")];
    state.marks.mark_glob(candidates, "*.rs");
    assert_eq!(state.marks.ids().len(), 3);
    state.marks.unmark_glob(candidates, "t??.rs");
    assert!(!state.marks.ids().contains("two"));
    state.marks.mark_glob(candidates, "?.md");
    assert!(state.marks.ids().contains("three"));
    state.marks.invert(["one", "two", "two"]);
    assert!(!state.marks.ids().contains("one"));
    assert!(state.marks.ids().contains("two"));
    state.marks.extend_range(["one".into(), "two".into()]);
    assert_eq!(state.marks.ids().len(), 4);
    state.marks.toggle("retained");
    assert_eq!(state.marks.ids().len(), 3);
    state.marks.unmark_glob(candidates, "*");
    assert!(state.marks.ids().is_empty());
    state
        .marks
        .mark_glob([("empty", ""), ("unicode", "ж")], "?");
    assert_eq!(
        state.marks.ids().iter().cloned().collect::<Vec<_>>(),
        vec!["unicode"]
    );
    state.marks.clear();
    assert!(state.marks.ids().is_empty());
}

#[test]
fn subtree_deduplication_crosses_unmarked_parents_and_bounds_cycles() {
    use super::marks::deduplicate_subtrees;
    use std::collections::BTreeSet;
    let marked = BTreeSet::from(["wt0".into(), "wt1".into(), "wt2".into()]);
    let parents = |id: &str| match id {
        "wt1" => Some("wt0".into()),
        "wt2" => Some("middle".into()),
        "middle" => Some("wt1".into()),
        _ => None,
    };
    assert_eq!(
        deduplicate_subtrees(&marked, parents),
        BTreeSet::from(["wt0".into()])
    );
    assert_eq!(marked.len(), 3);
    assert_eq!(deduplicate_subtrees(&marked, |_| None), marked);
    let cycle = BTreeSet::from(["a".into(), "b".into()]);
    assert_eq!(
        deduplicate_subtrees(&cycle, |id| Some(if id == "a" { "b" } else { "a" }.into())),
        BTreeSet::from(["a".into()])
    );
}

#[test]
fn selector_actions_are_hidden_and_disabled_with_a_reason() {
    use super::actions::{
        ActionContext, SlotActionId::*, VIRTUAL_PLACES, resolve_actions, visible_actions,
    };
    let context = ActionContext {
        selector_mode: true,
    };
    let all = resolve_actions(context);
    let visible = visible_actions(context);
    assert_eq!(all.len(), 27);
    assert_eq!(visible.len(), 19);
    for id in [
        OpenOrAgent,
        Copy,
        Move,
        RenameOrRelabel,
        DeleteToTrash,
        PurgeNow,
        Merge,
        Undo,
    ] {
        let action = all.iter().find(|a| a.id == id).unwrap();
        assert!(!action.enabled);
        assert_eq!(
            action.disabled_reason,
            Some("disabled in +wtui selector mode")
        );
        assert!(!visible.iter().any(|a| a.id == id));
    }
    for id in [
        SwitchProjects,
        SwitchBookmarks,
        SwitchContributions,
        Search,
        Menu,
        FilesInOpposite,
        Create,
        QuickPreview,
        PropertiesCard,
        CycleView,
        HistoryBack,
        HistoryForward,
        HistoryMenu,
        CycleSlotProvider,
        VirtualPlaces,
    ] {
        assert!(
            visible
                .iter()
                .any(|a| a.id == id && a.enabled && a.disabled_reason.is_none())
        );
    }
    for id in [CycleSlotProvider, Undo, Search, PurgeNow] {
        assert!(
            all.iter()
                .find(|a| a.id == id)
                .unwrap()
                .vwt_rule_note
                .is_some()
        );
    }
    let full = visible_actions(ActionContext::default());
    assert_eq!(full.len(), 27);
    for (index, action) in full.iter().enumerate() {
        assert!(action.enabled && action.disabled_reason.is_none());
        assert!(
            !action.label_en.is_empty()
                && !action.label_ru.is_empty()
                && !action.shortcut.is_empty()
        );
        assert!(!full[..index].iter().any(|a| a.id == action.id));
    }
    assert_eq!(VIRTUAL_PLACES.len(), 5);
    for (index, place) in VIRTUAL_PLACES.iter().enumerate() {
        assert!(!place.label_en.is_empty() && !place.label_ru.is_empty());
        assert!(!VIRTUAL_PLACES[..index].iter().any(|p| p.kind == place.kind));
    }
}

#[test]
fn history_is_bounded_and_new_navigation_discards_forward_entries() {
    use super::history::SlotHistory;
    let mut history = SlotHistory::new(3);
    assert_eq!(history.back(), None);
    assert_eq!(history.forward(), None);
    for path in ["/a", "/b", "/c", "/d"] {
        history.push(directory(path));
    }
    assert_eq!(
        history.entries(),
        &[directory("/b"), directory("/c"), directory("/d")]
    );
    assert_eq!(history.position(), 2);
    assert_eq!(history.back(), Some(&directory("/c")));
    assert_eq!(history.back(), Some(&directory("/b")));
    assert_eq!(history.back(), None);
    assert_eq!(history.forward(), Some(&directory("/c")));
    history.push(directory("/e"));
    assert_eq!(
        history.entries(),
        &[directory("/b"), directory("/c"), directory("/e")]
    );
    assert_eq!(history.forward(), None);
    history.push(directory("/e"));
    assert_eq!(history.entries().len(), 3);
    let mut tiny = SlotHistory::new(0);
    tiny.push(directory("/a"));
    tiny.push(directory("/b"));
    assert_eq!(tiny.entries(), &[directory("/b")]);
    assert_eq!(tiny.back(), None);
}

#[test]
fn repo_memory_round_trips_independently_per_canonical_common_dir() {
    use super::history::{RepoSlotMemory, RepoSlotMemoryMap, SlotViewKind};
    let defaults = RepoSlotMemory::default();
    assert_eq!(defaults.tree_columns, 2);
    let memory = RepoSlotMemory {
        view_mode: SlotViewKind::Treemap,
        tree_columns: 3,
        sort_key: "size".into(),
        expanded_ids: ["wt1".into(), "wt2".into()].into(),
        slot_linked: false,
    };
    let map = RepoSlotMemoryMap::from([
        ("/repo/.git".into(), memory),
        ("/other/.git".into(), defaults),
    ]);
    let json = serde_json::to_string(&map).unwrap();
    assert_eq!(
        serde_json::from_str::<RepoSlotMemoryMap>(&json).unwrap(),
        map
    );
    let toml = toml::to_string(&map).unwrap();
    assert_eq!(toml::from_str::<RepoSlotMemoryMap>(&toml).unwrap(), map);
    let mut view = SlotViewKind::List;
    for expected in [
        SlotViewKind::Columns,
        SlotViewKind::Bricks,
        SlotViewKind::Treemap,
        SlotViewKind::List,
    ] {
        view = view.next();
        assert_eq!(view, expected);
    }
}
