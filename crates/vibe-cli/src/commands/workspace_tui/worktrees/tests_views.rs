specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use inventory::Node;
use tui_store::dir_meta_cache::DirMeta;

pub(super) fn model(n: usize, family: bool) -> WorktreeModel {
    let common = Some(PathBuf::from("repo/.git"));
    let mut m = WorktreeModel {
        common: common.clone(),
        ..Default::default()
    };
    for i in 0..n {
        m.nodes.push(Node {
            key: SelectionKey {
                common: common.clone(),
                family_id: Some(format!("id-{i:03}")),
                path: format!("repo/tree-{i:03}").into(),
            },
            label: format!("tree-{i}"),
            primary: i == 0,
            slot: (7 + i % 8) as u64,
            parent: (family && i > 0).then_some(0),
            ..Default::default()
        });
    }
    m.finish();
    m
}
pub(super) fn app(n: usize, family: bool) -> WorkspaceApp {
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, ".".into(), None, true);
    a.worktrees.install(model(n, family));
    a.worktree_prefs.family_mode = family;
    a.worktree_prefs.right_pane_visible = false;
    a.worktree_prefs.default_view = View::Treemap;
    a.worktree_prefs.color_heuristic = true;
    a
}
pub(super) fn draw(a: &mut WorkspaceApp, w: u16, h: u16) -> Buffer {
    let r = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(r);
    a.draw_worktrees(r, &mut b);
    b
}
pub(super) fn key(a: &mut WorkspaceApp, k: K) {
    let _ = a.worktree_key(KeyEvent::new(k, KeyModifiers::NONE));
}
#[test]
fn wtw2_zoom_eight_nine_eight_retains_crumb_and_cache() {
    let mut a = app(9, true);
    for n in &a.worktrees.model.nodes {
        a.dir_cache.insert(DirMeta {
            path: n.key.path.clone(),
            rainbow_slot: Some(n.slot),
            ..Default::default()
        });
    }
    let before = a
        .dir_cache
        .iter()
        .map(|(_, m)| m.clone())
        .collect::<Vec<_>>();
    draw(&mut a, 100, 30);
    let parent = a.worktrees.layout.tiles[0].token;
    key(&mut a, K::Enter);
    for count in [8, 9, 8] {
        a.worktrees.install(model(count + 1, true));
        draw(&mut a, 100, 30);
        assert_eq!(a.worktrees.zoom[0].1, parent);
        assert_eq!(a.worktrees.layout.tiles.len(), count);
        for t in &a.worktrees.layout.tiles {
            let rank = t.id - 1;
            assert_eq!(
                t.token,
                if count <= 8 {
                    ColorToken {
                        slot: rank as u64,
                        step: 0,
                    }
                } else {
                    ColorToken {
                        slot: parent.slot,
                        step: 1 + (rank % 4) as u8,
                    }
                }
            );
        }
    }
    assert_eq!(
        a.dir_cache
            .iter()
            .map(|(_, m)| m.clone())
            .collect::<Vec<_>>(),
        before
    );
    key(&mut a, K::Backspace);
    assert_eq!(a.worktrees.cursor(), Some(0));
}
#[test]
fn wtw2_squarify_bounds_no_overlap_and_all_pages_reachable() {
    for (width, height) in [(40, 12), (60, 15)] {
        for n in [0, 1, 50, 100] {
            let mut a = app(n, false);
            let mut reached = HashSet::new();
            loop {
                draw(&mut a, width, height);
                let l = &a.worktrees.layout;
                let mut cells = HashSet::new();
                for t in &l.tiles {
                    assert!(!t.rect.is_empty());
                    assert_eq!(t.rect.intersection(l.area), t.rect);
                    for x in t.rect.x..t.rect.right() {
                        for y in t.rect.y..t.rect.bottom() {
                            assert!(cells.insert((x, y)));
                        }
                    }
                    reached.insert(t.id);
                }
                if reached.len() == n {
                    break;
                }
                let old = a.worktrees.cursor();
                key(&mut a, K::PageDown);
                assert_ne!(a.worktrees.cursor(), old);
            }
            assert_eq!(reached.len(), n);
        }
    }
    for n in 1..=25 {
        let items = (0..n)
            .map(|i| (i, if i == 0 { u64::MAX } else { 1 }))
            .collect::<Vec<_>>();
        let tiles = squarify::mosaic(Rect::new(7, 9, 5, 5), &items);
        assert_eq!(tiles.len(), n);
        assert!(tiles.iter().all(|(_, r)| !r.is_empty()));
    }
}
#[test]
fn wtw2_tree_cycle_compare_and_missing_primary() {
    let mut m = model(3, false);
    m.roots.clear();
    m.nodes[0].parent = Some(1);
    m.nodes[1].parent = Some(0);
    m.finish();
    assert!(m.warning.is_some());
    assert_eq!(m.roots.len(), 2);
    assert_eq!(m.nodes[1].live_descendant_count, 1);
    assert_eq!(
        m.compare_target(&m.nodes[0].key.path).unwrap(),
        m.nodes[1].key.path
    );
    assert_eq!(
        m.compare_target(&m.nodes[2].key.path).unwrap(),
        m.nodes[0].key.path
    );
    m.nodes[0].primary = false;
    assert!(m.compare_target(&m.nodes[2].key.path).is_err());
}
#[test]
fn wtw2_ascii_connectors_and_wide_label_clipping() {
    assert_eq!(list::connector(true, false), "|-");
    assert_eq!(list::connector(true, true), "`-");
    let mut a = app(3, true);
    a.worktree_prefs.default_view = View::List;
    a.theme = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        crate::commands::tree::tui::theme::Tier::T0,
    );
    a.worktrees.model.nodes[1].label = repos::safe_text("界界界");
    let b = draw(&mut a, 6, 6);
    let row = (0..6).map(|x| b[(x, 2)].symbol()).collect::<String>();
    assert!(row.contains("|-界"), "{row:?}");
    assert!(!row.chars().any(char::is_control));
    a.worktrees.model.nodes[1].label = repos::safe_text("界\u{1b}\n界界界");
    let buf = draw(&mut a, 40, 6);
    let row = (0..40).map(|x| buf[(x, 2)].symbol()).collect::<String>();
    assert!(!row.chars().any(char::is_control));
}
