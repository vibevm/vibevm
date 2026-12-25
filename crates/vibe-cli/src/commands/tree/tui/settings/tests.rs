#![deny(unsafe_code)]
//! Tests for the `vibe.tree.*` settings bridge (PROP-037 §9).
//!
//! File-backed submodule of [`super`] — split out so the cell stays under the
//! 600-line AI-Native file budget. Every test builds a [`super::TreeSettings`]
//! against a tempdir so persistence round-trips never touch the operator's real
//! `~/.vibe/`.

#![allow(clippy::unwrap_used)]

use std::path::Path;

use super::*;
use tempfile::tempdir;
use vibe_settings::loader::classify_with_home;

/// Classify a path's layer using the home resolved at launch (parity with
/// the loader's classifier — exercised so the wiring stays consistent).
fn classify(path: &Path) -> Layer {
    classify_with_home(path, super::home_dot_vibe().parent())
}

/// Build a `TreeSettings` whose L1 sits at `dir/settings.toml` and whose L2/L3
/// point at absent files in the same tempdir, so only L1 contributes.
fn settings_in(dir: &Path) -> TreeSettings {
    TreeSettings::with_paths(
        dir.join("settings.toml"),
        dir.join("missing-l2.toml"),
        dir.join("missing-l3.toml"),
    )
}

#[test]
fn schema_declares_tree_keys_and_global_language() {
    let s = TreeSettings::new();
    let schema = s.schema();
    for path in [
        KEY_UI_LANGUAGE,
        KEY_PALETTE,
        KEY_TIER,
        KEY_MODE,
        KEY_SORT,
        KEY_SHAPE,
        KEY_STATIC_FIRST,
    ] {
        assert!(schema.contains(path), "schema declares {path}");
    }
    // palette + mode + sort + shape + static-first carry defaults; tier does not.
    assert_eq!(
        schema.get(KEY_PALETTE).unwrap().scope,
        Scope::User,
        "palette is User-scoped"
    );
    assert!(
        schema.get(KEY_TIER).unwrap().default.is_none(),
        "tier has no default (auto-detect)"
    );
}

#[test]
fn last_project_round_trips_through_l1_and_blank_reads_absent() {
    let dir = tempdir().unwrap();
    let s = settings_in(dir.path());

    // Absent until the first open records one.
    assert!(s.last_project(&s.load()).is_none());

    // Recorded value round-trips through the L1 file.
    s.set(
        KEY_LAST_PROJECT,
        toml::Value::String("C:/proj/vibevm".into()),
    );
    assert_eq!(
        s.last_project(&s.load()),
        Some(std::path::PathBuf::from("C:/proj/vibevm")),
    );

    // A blank value reads back as absent (so it falls through to the picker).
    s.set(KEY_LAST_PROJECT, toml::Value::String("   ".into()));
    assert!(s.last_project(&s.load()).is_none());
}

#[test]
fn loading_palette_mocha_builds_a_mocha_theme() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.toml"),
        "[vibe.tree]\npalette = \"catppuccin-mocha\"\n",
    )
    .unwrap();
    let s = settings_in(dir.path());
    let rp = s.load();
    let theme = s.theme(&rp);
    assert_eq!(theme.palette_name(), "catppuccin-mocha");
}

#[test]
fn tier_setting_overrides_detection() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("settings.toml"), "[vibe.tree]\ntier = 1\n").unwrap();
    let s = settings_in(dir.path());
    let rp = s.load();
    let theme = s.theme(&rp);
    assert_eq!(theme.tier(), Tier::T1);
}

#[test]
fn missing_settings_yield_defaults() {
    let dir = tempdir().unwrap();
    let s = settings_in(dir.path());
    let rp = s.load();
    let theme = s.theme(&rp);
    assert_eq!(theme.palette_name(), "misanthropic-dark");
    let snap = s.snapshot(&rp);
    assert_eq!(snap.mode, DisplayMode::All);
    assert_eq!(snap.sort, Ordering::Topological);
    assert_eq!(snap.shape, TreeShape::MembersAsRoots);
    assert!(snap.static_first);
}

#[test]
fn corrupt_settings_are_swallowed_to_defaults() {
    let dir = tempdir().unwrap();
    std::fs::write(dir.path().join("settings.toml"), "not = valid = toml\n").unwrap();
    let s = settings_in(dir.path());
    // A parse error short-circuits load_all → the resolver sees an empty
    // triple → every key resolves to its default. The launch never breaks.
    let rp = s.load();
    let theme = s.theme(&rp);
    assert_eq!(theme.palette_name(), "misanthropic-dark");
}

#[test]
fn mode_round_trips_through_persist_and_reload() {
    let dir = tempdir().unwrap();
    let s = settings_in(dir.path());

    // Initially absent → default (All).
    assert_eq!(s.snapshot(&s.load()).mode, DisplayMode::All);

    // Persist mode = "tabs".
    s.set(
        KEY_MODE,
        toml::Value::String(mode_label(DisplayMode::Tabs).into()),
    );

    // Reload → restored.
    assert_eq!(s.snapshot(&s.load()).mode, DisplayMode::Tabs);

    // The file on disk carries the value under [vibe.tree].
    let on_disk = std::fs::read_to_string(dir.path().join("settings.toml")).unwrap();
    assert!(on_disk.contains("[vibe.tree]"));
    assert!(on_disk.contains("mode = \"tabs\""));
}

#[test]
fn setting_a_key_to_its_default_drops_it_from_the_file() {
    let dir = tempdir().unwrap();
    let s = settings_in(dir.path());
    s.set(
        KEY_MODE,
        toml::Value::String(mode_label(DisplayMode::Tabs).into()),
    );
    s.set(
        KEY_MODE,
        toml::Value::String(mode_label(DisplayMode::All).into()),
    );
    // Back to default → diff-from-default removes it → the file has no
    // `mode` key (and the now-empty `[vibe.tree]` table collapses away).
    let on_disk = std::fs::read_to_string(dir.path().join("settings.toml")).unwrap();
    assert!(
        !on_disk.contains("mode"),
        "default-valued key dropped: {on_disk}"
    );
}

#[test]
fn persist_preserves_a_sibling_key_and_comments() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, "# my note\n[vibe.tree]\nshape = \"pruned-tree\"\n").unwrap();

    let s = settings_in(dir.path());
    s.set(
        KEY_MODE,
        toml::Value::String(mode_label(DisplayMode::Tabs).into()),
    );

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("my note"), "operator comment preserved");
    assert!(after.contains("mode = \"tabs\""), "new key written");
    assert!(
        after.contains("shape = \"pruned-tree\""),
        "sibling key preserved"
    );
}

#[test]
fn set_recovers_a_scalar_blocking_the_dotted_descent() {
    // An L1 that had `vibe = "x"` then receives `vibe.tree.mode` — the
    // library's dotted set (set_in_layer) replaces the scalar with a table so
    // the path lands; pinned here so the TUI keeps the recovery its old local
    // set_dotted carried now that the mutation is the library's.
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, "vibe = \"x\"\n").unwrap();
    let s = settings_in(dir.path());
    s.set(
        KEY_MODE,
        toml::Value::String(mode_label(DisplayMode::Tabs).into()),
    );
    let rp = s.load();
    assert_eq!(s.snapshot(&rp).mode, DisplayMode::Tabs, "the key landed");
}

#[test]
fn vfs2_ui_and_worktree_prefs_round_trip_l1_failure_and_l2_shadow_reporting() -> anyhow::Result<()>
{
    use super::ui_prefs::*;
    use crate::commands::prefs::LayerPaths;
    let tmp = tempdir()?;
    let paths = LayerPaths {
        l1: tmp.path().join("l1"),
        l2: tmp.path().join("l2"),
        l3: tmp.path().join("l3"),
    };
    let settings = TreeSettings::with_paths(paths.l1.clone(), paths.l2.clone(), paths.l3.clone());
    let (mode, wt) = read_ui_prefs(&settings.load());
    assert_eq!(mode, UiLaunchMode::Full);
    assert_eq!(
        wt,
        WorktreePrefs {
            color_heuristic: true,
            monochrome_role: MonochromeRole::Accent,
            default_view: WorktreeViewMode::Auto,
            family_mode: true,
            right_pane_visible: true,
            split_percent: 50,
            auto_threshold: 8,
            treemap_metric: TreemapMetric::Descendants,
            tree_columns: 2,
        }
    );
    for key in [
        DEFAULT_MODE,
        COLOR_HEURISTIC,
        MONOCHROME_ROLE,
        DEFAULT_VIEW,
        FAMILY_MODE,
    ] {
        assert_eq!(settings.schema().get(key).unwrap().scope, Scope::User);
        assert!(settings.load().get(key).is_some());
    }
    std::fs::write(
        &paths.l1,
        "[vibe.ui]\nlanguage = 'en'\n[vibe.worktrees]\ncolor_heuristic = false\nmonochrome_role = 'vibe-orange'\ndefault_view = 'bricks'\nfamily_mode = false\n",
    )?;
    assert_eq!(
        write_default_mode_l1(&paths, UiLaunchMode::Simple)?.shadowed_by,
        None
    );
    assert_eq!(
        read_ui_prefs(&settings.load()),
        (
            UiLaunchMode::Simple,
            WorktreePrefs {
                color_heuristic: false,
                monochrome_role: MonochromeRole::VibeOrange,
                default_view: WorktreeViewMode::Bricks,
                family_mode: false,
                right_pane_visible: true,
                split_percent: 50,
                auto_threshold: 8,
                treemap_metric: TreemapMetric::Descendants,
                tree_columns: 2,
            }
        )
    );
    assert!(std::fs::read_to_string(&paths.l1)?.contains("language"));
    for (path, layer) in [(&paths.l2, Layer::L2), (&paths.l3, Layer::L3)] {
        std::fs::write(path, "[vibe.ui]\ndefault_mode = 'zen'\n")?;
        assert_eq!(
            write_default_mode_l1(&paths, UiLaunchMode::Full)?.shadowed_by,
            Some(layer)
        );
        assert_eq!(read_ui_prefs(&settings.load()).0, UiLaunchMode::Zen);
    }
    // A regular file as the parent fails on all platforms, even as root.
    let blocked = LayerPaths {
        l1: paths.l1.join("not-a-directory"),
        ..paths
    };
    assert!(write_default_mode_l1(&blocked, UiLaunchMode::Zen).is_err());
    Ok(())
}

#[test]
fn classify_helper_is_total() {
    // Smoke: the classifier never panics on the conventional paths.
    let _ = classify(std::path::Path::new("/x/.vibe/settings.toml"));
}

#[test]
fn parse_palette_falls_back_on_unknown() {
    assert_eq!(
        parse_palette(Some("nonsense")),
        PaletteName::MisanthropicDark
    );
    assert_eq!(parse_palette(None), PaletteName::MisanthropicDark);
    for name in [
        PaletteName::RosePine,
        PaletteName::Mocha,
        PaletteName::Macchiato,
        PaletteName::Frappe,
        PaletteName::Latte,
        PaletteName::MisanthropicLight,
        PaletteName::MisanthropicDark,
        PaletteName::Midnight,
    ] {
        assert_eq!(parse_palette(Some(name.label())), name);
        assert_eq!(Theme::new(name, Tier::T3).palette_name(), name.label());
    }
}

#[test]
fn canonical_history_uses_explicit_settings_root_and_legacy_fallback() {
    let dir = tempdir().unwrap();
    let s = settings_in(dir.path());
    s.try_set(
        KEY_LAST_PROJECT,
        toml::Value::String("/legacy/project".into()),
    )
    .unwrap();
    assert_eq!(
        s.last_project(&s.load()),
        Some(PathBuf::from("/legacy/project"))
    );
    assert!(!dir.path().join("tui").exists());
    let project = dir.path().join("current");
    s.remember_project(&project);
    assert!(dir.path().join("tui/tree/state.toml").is_file());
    assert_eq!(s.last_project(&s.load()), Some(project));
    std::fs::write(dir.path().join("tui/tree/state.toml"), "not = valid = toml").unwrap();
    assert_eq!(
        s.last_project(&s.load()),
        Some(PathBuf::from("/legacy/project"))
    );
}

#[test]
fn wtw1_worktree_defaults_clamps_round_trip_and_shadowed_writes() -> anyhow::Result<()> {
    use super::ui_prefs::*;
    use crate::commands::prefs::LayerPaths;
    let tmp = tempdir()?;
    let paths = LayerPaths {
        l1: tmp.path().join("l1"),
        l2: tmp.path().join("l2"),
        l3: tmp.path().join("l3"),
    };
    let settings = TreeSettings::with_paths(paths.l1.clone(), paths.l2.clone(), paths.l3.clone());
    let wt = || read_ui_prefs(&settings.load()).1;
    let prefs = wt();
    assert!(prefs.right_pane_visible);
    assert_eq!(
        (
            prefs.split_percent,
            prefs.auto_threshold,
            prefs.treemap_metric
        ),
        (50, 8, TreemapMetric::Descendants)
    );
    assert_eq!(TreemapMetric::OPTIONS, &["descendants", "disk-bytes"]);
    for (key, value) in [
        (RIGHT_PANE_VISIBLE, false.into()),
        (TREEMAP_METRIC, "disk-bytes".into()),
        (SPLIT_PERCENT, 1000.into()),
        (AUTO_THRESHOLD, (-1).into()),
    ] {
        assert_eq!(set_worktree_pref_key(&paths, key, value)?.shadowed_by, None);
    }
    let prefs = wt();
    assert!(!prefs.right_pane_visible);
    assert_eq!(
        (
            prefs.split_percent,
            prefs.auto_threshold,
            prefs.treemap_metric
        ),
        (75, 1, TreemapMetric::DiskBytes)
    );
    set_worktree_pref_key(&paths, SPLIT_PERCENT, 0.into())?;
    set_worktree_pref_key(&paths, AUTO_THRESHOLD, 1000.into())?;
    assert_eq!((wt().split_percent, wt().auto_threshold), (25, 64));
    for (layer, path) in [(Layer::L2, &paths.l2), (Layer::L3, &paths.l3)] {
        std::fs::write(path, "[vibe.worktrees]\nsplit_percent = 42\n")?;
        assert_eq!(
            set_worktree_pref_key(&paths, SPLIT_PERCENT, 60.into())?.shadowed_by,
            Some(layer)
        );
        assert_eq!(wt().split_percent, 42);
    }
    assert!(std::fs::read_to_string(paths.l1)?.contains("split_percent = 60"));
    Ok(())
}

#[test]
fn env_ui_lang_and_tier_parse_and_initialize_tree_tui() -> anyhow::Result<()> {
    use super::ui_prefs::*;
    use crate::commands::{
        tg_i18n::UiLang,
        tree::{
            model::*,
            tui::{render, snapshot, state::App, theme::Tier},
        },
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};

    assert_eq!(parse_ui_lang_env(Some("ru")), Some(UiLang::Ru));
    assert_eq!(parse_ui_lang_env(Some("EN")), Some(UiLang::En));
    assert_eq!(parse_ui_lang_env(Some("de")), None);
    assert_eq!(parse_ui_tier_env(Some("T0")), Some(Tier::T0));
    assert_eq!(parse_ui_tier_env(Some("t3")), Some(Tier::T3));
    assert_eq!(parse_ui_tier_env(Some("0")), Some(Tier::T0));
    assert_eq!(ui_lang_code(UiLang::Ru), "ru");
    assert_eq!(ui_tier_code(Tier::T0), "T0");

    let tmp = tempdir()?;
    if std::env::var_os("VIBE_TEST_TREE_ENV_CHILD").is_some() {
        let tree = PackageTree {
            schema_version: SCHEMA_VERSION,
            generated_at: None,
            tool_version: None,
            project: Project {
                root: "/tmp/x".into(),
                name: None,
                is_workspace: false,
                self_coord: "org.vibevm.core/vibevm".into(),
            },
            roots: vec![],
            packages: vec![],
            boot: Boot {
                renamed_anchors: vec![],
                static_lane_name: "STATIC.xml".into(),
                static_md: None,
                index_md: IndexLane {
                    present: false,
                    state: LaneState::Absent,
                    error: None,
                    path: String::new(),
                    static_pointer: None,
                    entries: vec![],
                },
            },
            in_place_specs: vec![],
            diagnostics: vec![],
        };
        let mut app = App::new(tree);
        assert_eq!((app.lang, app.theme.tier()), (UiLang::Ru, Tier::T0));
        app.apply_prefs(settings_in(tmp.path()));
        assert_eq!((app.lang, app.theme.tier()), (UiLang::Ru, Tier::T0));
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 12));
        render::draw(buf.area, &mut buf, &mut app);
        let text = snapshot::to_text(&buf);
        assert!(
            text.contains("Пакеты: 0") && text.contains("порядок"),
            "{text}"
        );
        return Ok(());
    }
    let test =
        "commands::tree::tui::settings::tests::env_ui_lang_and_tier_parse_and_initialize_tree_tui";
    let out = std::process::Command::new(std::env::current_exe()?)
        .envs([
            ("VIBE_TEST_TREE_ENV_CHILD", "1"),
            ("VIBE_UI_LANG", "ru"),
            ("VIBE_UI_TIER", "T0"),
            ("COLORTERM", "truecolor"),
        ])
        .env("HOME", tmp.path())
        .args(["--exact", test])
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}
