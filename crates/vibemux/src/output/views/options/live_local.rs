#![deny(unsafe_code)]
use super::*;

#[test]
fn every_registered_local_option_edits_and_resets() {
    let cases = [
        ("agents.launch.show", "all"),
        ("vibemux.launcher.favorites", r#"["system:path:vim"]"#),
        ("vibemux.launcher.hidden", r#"["system:path:less"]"#),
        (
            "vibemux.launcher.kind_override",
            r#"{"system:path:vim":"tui"}"#,
        ),
        ("vibemux.leader", "f12"),
        ("vibemux.ribbon_mode", "expanded"),
        ("vibemux.dock_visibility", "off"),
        ("vibemux.theme", "light"),
        ("vibemux.mouse", "false"),
        ("vibemux.slim", "false"),
        ("vibemux.broadcast", "true"),
        ("vibemux.direct_keys", "true"),
        ("vibemux.tmux_shim", "false"),
        ("vibemux.reduced_motion", "true"),
        (
            "vibemux.restore.program",
            if cfg!(windows) { "cmd" } else { "sh" },
        ),
        ("vibemux.restore.allow_list", r#"["sh"]"#),
        ("vibemux.trusted_repos", r#"["example"]"#),
        ("vibemux.grids", r#"{"test":{"start_cmd":"sh"}}"#),
    ];
    assert_eq!(cases.len(), LOCAL.len());
    for (name, value) in cases {
        let d = Display {
            width: 240,
            height: 36,
            lang: UiLang::En,
            tier: vibe_tui_kit::UiTier::T3,
        };
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.toml");
        let default = &LOCAL[name];
        for stage in 0..3 {
            let mut v = Views::default();
            v.load_path(d, Some(path.clone()));
            v.page = "options";
            let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
            let mut press = |k| {
                v.option_page(d, Some(k), &mut b, &mut Pending::default());
                (0..d.width).map(|x| b[(x, 1)].symbol()).collect::<String>()
            };
            let mut row = String::new();
            for c in format!("/{name}").chars() {
                row = press(K::Char(c));
            }
            assert!(
                row.starts_with(&format!("-s {name}"))
                    && row.contains(&format!("default: {default:?}")),
                "{row}"
            );
            let file = if name.starts_with("vibemux.launcher.") {
                "launchers.toml:"
            } else {
                "settings.toml:"
            };
            assert_eq!(row.contains(file), stage == 1, "{row}");
            if stage == 0 {
                press(K::Enter);
                for _ in default.chars() {
                    press(K::Backspace);
                }
                for c in value.chars() {
                    press(K::Char(c));
                }
                press(K::Enter);
            } else if stage == 1 {
                assert!(row.contains(value), "{row}");
                press(K::Delete);
            } else {
                assert!(row.contains(" default ·"), "{row}");
                assert!(row.contains(&format!("{default:16} ")), "{row}");
            }
        }
    }
}

#[test]
fn launcher_filter_lists_shared_catalog_settings() {
    let d = Display {
        width: 180,
        height: 36,
        lang: UiLang::Ru,
        tier: vibe_tui_kit::UiTier::T3,
    };
    let mut v = Views::default();
    v.load_path(d, None);
    let mut b = Buffer::empty(Rect::new(0, 0, d.width, d.height));
    for c in "/launcher".chars() {
        v.option_page(d, Some(K::Char(c)), &mut b, &mut Pending::default());
    }
    let text: String = b.content.iter().map(|c| c.symbol()).collect();
    for (name, _) in launchers::KEYS {
        assert!(text.contains(&format!("-s {name}")));
    }
    assert!(text.contains("по умолчанию ·"));
    assert!(!text.contains("vibemux.mouse"));
}
