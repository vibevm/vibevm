#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{tests_views::*, *};

#[test]
fn d10_coordinates_preserve_labels_and_locked_badges_in_lists_and_tiles() {
    let mut a = app(3, false);
    for (i, label, branch) in [
        (0, "feat/dormant", "hotfix/other"),
        (1, "feat/billing", "feat/billing"),
    ] {
        let n = &mut a.worktrees.model.nodes[i];
        n.place_label = label.into();
        n.branch = Some(branch.into());
        n.label = format!("old-{i} [locked]");
    }
    a.worktrees.model.nodes[2].label = "synthetic [locked]".into();
    for view in [View::List, View::Treemap] {
        a.worktree_prefs.default_view = view;
        let buf = draw(&mut a, 180, 30);
        let text: String = (0..30)
            .map(|y| (0..180).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        for label in ["feat/dormant : hotfix/other", "feat/billing", "synthetic"] {
            assert!(
                text.lines()
                    .any(|row| row.contains(label) && row.contains("locked")),
                "{text}"
            );
        }
        assert!(!text.contains("feat/billing : feat/billing"));
        assert!(!text.contains("[locked]") && !text.contains(" : @?"));
    }
}
