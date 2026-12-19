#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::branches::{BranchPlaceItem, BranchTagItem, BranchesState};
use vibe_wt::{BranchStatusGlyph, BranchTreeInventory, BranchTreeNode, family::BranchHome};
fn branches() -> BranchesState {
    let root = PathBuf::from("/tmp/vwt-uis/atlas");
    let mut state = BranchesState::new(root.clone());
    let mut nodes = vec![];
    for (name, id, ahead, behind) in [
        ("main", 0, 0, 0),
        ("feature/clock", 1, 4, 5),
        ("feature/maps", 2, 2, 8),
        ("release/1.1", 4, 0, 0),
        ("review", 3, 0, 2),
    ] {
        let place = format!("wt{id}");
        if id != 4 {
            state.places.push(BranchPlaceItem {
                id: place.clone(),
                label: name.into(),
                branch: Some(name.into()),
                path: root.join(&place),
                is_primary: id == 0,
            });
        }
        nodes.push(BranchTreeNode {
            full_ref: format!("refs/heads/{name}"),
            name: name.into(),
            short_oid: None,
            tip_oid: None,
            is_default: id == 0,
            is_remote: false,
            logical_parent: None,
            merge_target: None,
            home: if id == 4 {
                BranchHome::Shelved
            } else {
                BranchHome::Active {
                    place_id: place.clone(),
                }
            },
            place_path: None,
            place_label: None,
            where_label: if id == 4 {
                "shelved".into()
            } else {
                format!("open in {place} ({name})")
            },
            status_glyph: if id == 0 {
                BranchStatusGlyph::Dirty
            } else {
                BranchStatusGlyph::Clean
            },
            has_shelf: false,
            shelf_summary: None,
            dirty_count: None,
            ahead_of_target: ahead,
            behind_of_target: behind,
            integrated: false,
            has_own_commits: true,
            needs_alignment: false,
            parent_index: None,
            children: vec![],
        });
    }
    state.inventory = Some(BranchTreeInventory {
        common_dir: root.join(".git"),
        repo_name: "atlas".into(),
        default_branch: "main".into(),
        nodes,
        roots: (0..5).collect(),
    });
    state.selected_ref = Some("refs/heads/main".into());
    state.tags.push(BranchTagItem {
        name: "v1.0".into(),
        full_ref: "refs/tags/v1.0".into(),
        target_oid: "e81a364".into(),
        annotated: false,
    });
    state
}
#[test]
#[ignore = "requires explicit VIBE_W2_CAPTURE_DIR"]
fn wave_two_comparisons() {
    let out = PathBuf::from(std::env::var_os("VIBE_W2_CAPTURE_DIR").unwrap());
    fs::create_dir_all(&out).unwrap();
    let state = branches();
    for name in [
        "02-files",
        "02-files-viewer",
        "05-worktrees-tree",
        "05-worktrees-columns",
        "05-worktrees-bricks",
        "06-branches",
    ] {
        let screen = if name.starts_with("02") {
            Screen::Files
        } else if name.starts_with("05") {
            Screen::Worktrees
        } else {
            Screen::Branches
        };
        let mut app = WorkspaceApp::new(screen, None, "/tmp/vwt-uis/atlas".into(), None, true);
        app.files.atlas_files(false, name.ends_with("viewer"));
        for (w, h) in [(120, 36), (80, 24), (64, 24)] {
            for tier in [Tier::T3, Tier::T0] {
                for (l, lang) in [(UiLang::En, "en"), (UiLang::Ru, "ru")] {
                    app.lang = l;
                    app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
                    buf.set_style(buf.area, app.theme.panel());
                    app.mouse.hits.clear();
                    app.draw_chrome(Rect::new(0, 0, w, 2), &mut buf);
                    let area = Rect::new(0, 2, w, h - 2);
                    match screen {
                        Screen::Files => {
                            let coords = HeaderCoords {
                                repo_name: "atlas".into(),
                                place_label: "atlas".into(),
                                branch: "main".into(),
                                rel_path: String::new(),
                            };
                            buf.set_string(
                                0,
                                0,
                                coords.format_line(tier == Tier::T0, 24),
                                app.theme.status_value(),
                            );
                            app.files.draw(
                                area,
                                &mut buf,
                                &app.theme,
                                &app.color_policy,
                                &app.dir_cache,
                                l,
                            );
                        }
                        Screen::Worktrees => {
                            app.atlas_worktrees(name);
                            app.draw_worktrees(area, &mut buf);
                        }
                        _ => state.draw(area, &mut buf, &app.theme, l),
                    }
                    save(&buf, out.join(format!("{name}-{w}x{h}-{tier:?}-{lang}")));
                }
            }
        }
    }
}
