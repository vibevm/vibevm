#![deny(unsafe_code)]
use vibe_mux::{
    model::{OptionStore, Window, options::WindowSize::*},
    panes::Action,
    protocol::{ClientCapabilities, ClientId, PaneId, Size, TermSize},
    wm::{ArrangementIntention, DesktopIntention, split::SplitNode},
};
use vibemux::services::settings::VibemuxSettings;
// effect-witness: vibemux.*
#[test]
fn layered_user_edit_never_promotes_repository_commands() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let shared = "[vibemux.grids.dev]\nstart_cmd='shared'";
    let local = "[vibemux.grids.dev]\nstart_cmd='local'";
    let user = "vibemux.trusted_repos=['repo']";
    let mut prefs = VibemuxSettings::load(user, shared, local, "repo").unwrap();
    assert_eq!(prefs.start_cmd("dev"), Some("local"));
    prefs.edit(|p| p.reduced_motion = true).unwrap();
    prefs.save(&path).unwrap();
    let saved = std::fs::read_to_string(path).unwrap();
    for (l2, l3, expected) in [
        ("", "", None),
        (shared, "", Some("shared")),
        (shared, local, Some("local")),
    ] {
        let p = VibemuxSettings::load(&saved, l2, l3, "repo").unwrap();
        assert!(p.effective().reduced_motion);
        assert_eq!(p.start_cmd("dev"), expected);
    }
}
// effect-witness: window-size
#[test]
fn desktop_geometry_uses_all_four_window_policies() {
    for (policy, expected) in [(Latest, 100), (Largest, 120), (Smallest, 60), (Manual, 80)] {
        let mut opts = OptionStore::default();
        opts.window_size = policy;
        opts.default_size = Size { cols: 80, rows: 24 };
        let mut w = Window::new(
            "desk".into(),
            ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(1))),
            PaneId(1),
            &opts,
        );
        for (i, cols) in [120, 60, 100].into_iter().enumerate() {
            let caps = ClientCapabilities {
                size: TermSize {
                    cols,
                    rows: 24,
                    xpixel: 0,
                    ypixel: 0,
                },
                read_only: false,
                ignore_size: false,
                tier_t3: true,
                is_ui_client: true,
                label: String::new(),
            };
            w.update_size(
                ClientId(i as u64 + 1),
                &caps,
                Action::Take,
                std::time::Instant::now(),
            );
        }
        assert_eq!(w.sizing().size().cols, expected, "{policy:?}");
    }
}
