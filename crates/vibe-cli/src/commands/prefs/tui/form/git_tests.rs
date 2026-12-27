#![deny(unsafe_code)]
use super::*;
use crate::commands::{
    prefs::tui::{
        settings::{
            builtin_registry,
            git::{GROUP, ID, KEYS},
        },
        state::{PrefsApp, PrefsCtx},
    },
    tg_i18n::UiLang,
    tree::tui::theme::{PaletteName, Theme, Tier},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::fs;
use unicode_width::UnicodeWidthStr;
use vibe_settings::{
    loader::LayeredRaw,
    resolver::resolve,
    schema::{Schema, Scope},
};
use vibe_wt::config::git_settings::*;

fn fixture() -> (tempfile::TempDir, PrefsApp, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("界".repeat(60));
    fs::create_dir_all(root.join(".vibe")).unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(&root)
            .status()
            .unwrap()
            .success()
    );
    let schema = Schema::new();
    let prefs = resolve(
        LayeredRaw::default(),
        &schema,
        toml::Table::new(),
        toml::Table::new(),
    );
    let mut app = PrefsApp::new(prefs, schema, PrefsCtx::new(true));
    let l2 = root.join(".vibe/settings.toml");
    fs::write(&l2, "[broken").unwrap();
    app.bind_paths(
        tmp.path().join("settings.toml"),
        l2,
        root.join(".vibe/settings.local.toml"),
    );
    app.open_page_focused(ID, KEYS[0]);
    (tmp, app, root.join(".git"))
}
#[test]
fn git_leaf_loads_only_l1_and_common_and_resets_to_inherit() {
    let r = builtin_registry();
    let page = r.pages().iter().find(|p| p.id == ID).unwrap();
    assert_eq!(page.parent_id.as_deref(), Some(GROUP));
    assert_eq!(page.keys, KEYS);
    let (_tmp, mut app, common) = fixture();
    let f = app.form.as_mut().unwrap();
    assert_eq!(f.fields.len(), KEYS.len());
    for (field, key) in f.fields.iter().zip(KEYS) {
        assert_eq!(field.key, key);
        assert_eq!(field.meta.scope, Scope::Machine);
        assert_eq!(field.meta.default.as_ref(), Some(&field.value()));
    }
    let paths = f.paths.clone();
    for i in [0, 1, 3, 4] {
        f.fields[i].control.activate();
    }
    f.fields[2].control = build_control(&f.fields[2].meta, Some(&toml::Value::from("fix: {path}")));
    assert!(app.save());
    let s = resolve_git_settings(&common, &paths.l1).unwrap();
    assert_eq!(s.origin, SettingsOrigin::UserL1);
    assert_eq!(s.commit_mode, CommitMode::Changelists);
    assert!(
        s.accept_commits_immediately && !s.accept_run_hooks && !s.delete_empty_inactive_on_commit
    );
    assert_eq!(s.accept_message_template, "fix: {path}");
    let f = app.form.as_mut().unwrap();
    f.cycle_write_layer();
    f.fields[0].control.activate();
    assert!(app.save());
    let s = resolve_git_settings(&common, &paths.l1).unwrap();
    assert_eq!(s.origin, SettingsOrigin::RepoOverride);
    assert_eq!(s.commit_mode, CommitMode::Staging);
    let f = app.form.as_mut().unwrap();
    f.clear_focused(&app.schema, &app.prefs).unwrap();
    assert_eq!(f.fields[0].value().as_str(), Some("changelists"));
    assert_eq!(
        resolve_git_settings(&common, &paths.l1).unwrap().origin,
        SettingsOrigin::UserL1
    );
    assert_eq!(fs::read_to_string(paths.l2).unwrap(), "[broken");
    assert!(!paths.l3.exists());
}
#[test]
fn git_rows_fit_both_locales_and_mono_at_narrow_widths() {
    let (_tmp, mut app, common) = fixture();
    save_git_settings(&common, Some(CommitMode::Changelists)).unwrap();
    let f = app.form.as_mut().unwrap();
    f.reset(&app.prefs);
    for (w, tier) in [(80, Tier::T3), (64, Tier::T0), (38, Tier::T0)] {
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        for l in [UiLang::En, UiLang::Ru] {
            let area = Rect::new(0, 0, w, 24);
            let mut buf = Buffer::empty(area);
            render::render_with_lang(area, &mut buf, f, &app.prefs, &theme, l);
            let lines: Vec<String> = (0..24)
                .map(|y| {
                    (0..w)
                        .filter_map(|x| {
                            let c = buf[(x, y)].symbol();
                            if x > 0 && buf[(x - 1, y)].symbol().width() == 2 {
                                None
                            } else {
                                Some(c)
                            }
                        })
                        .collect::<String>()
                        .trim_end()
                        .to_owned()
                })
                .collect();
            assert!(lines.iter().all(|s| s.width() <= usize::from(w.min(76))));
            assert!(
                lines[3].contains(l.tr("Repository", "В репозитории")) && lines[3].ends_with('…')
            );
            assert!(lines[0].contains(l.tr("Prepare commit", "Как готовить коммит")));
        }
    }
}

#[test]
fn git_page_scrolls_into_view_and_names_actions_and_repository() {
    let (_tmp, mut app, _) = fixture();
    let area = Rect::new(0, 0, 80, 24);
    for l in [UiLang::Ru, UiLang::En] {
        app.lang = l;
        app.table.set_row_offset(0);
        let mut buf = Buffer::empty(area);
        crate::commands::prefs::tui::render::draw_with_hits(
            area,
            &mut buf,
            &mut app,
            &mut Default::default(),
        );
        let pane = |xs: std::ops::Range<u16>| {
            (0..24)
                .map(|y| xs.clone().map(|x| buf[(x, y)].symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let left = pane(0..26);
        assert!(left.contains("Git"), "{left}");
        let right = pane(26..80);
        for expected in [
            "Git · 界",
            l.tr("[ ] commit hunk immediately", "[ ] сразу коммитит кусок"),
            l.tr("[x] run hooks", "[x] запускать"),
            l.tr(
                "[x] delete when inactive",
                "[x] удалять, когда перестаёт быть активным",
            ),
        ] {
            assert!(right.contains(expected), "missing {expected}: {right}");
        }
        assert_eq!(
            right
                .split(super::super::settings::git::label(5, l))
                .next()
                .unwrap()
                .matches(l.tr("stored: user", "хранится: у вас"))
                .count(),
            3
        );
    }
}

#[test]
fn git_workflow_controls_render_and_round_trip() {
    let (_tmp, mut app, _) = fixture();
    let f = app.form.as_mut().unwrap();
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    for i in 5..KEYS.len() {
        f.focus = i;
        for l in [UiLang::En, UiLang::Ru] {
            let area = Rect::new(0, 0, 80, 24);
            let mut buf = Buffer::empty(area);
            render::render_with_lang(area, &mut buf, f, &app.prefs, &theme, l);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains(super::super::settings::git::label(i, l)));
        }
        f.fields[i].control.activate();
        assert_ne!(f.fields[i].baseline, f.fields[i].value());
    }
    let expected: Vec<_> = f.fields.iter().map(|f| f.value()).collect();
    assert!(app.save());
    let f = app.form.as_mut().unwrap();
    f.reset(&app.prefs);
    assert!(!f.is_modified());
    assert_eq!(
        expected,
        f.fields.iter().map(|f| f.value()).collect::<Vec<_>>()
    );
}

#[test]
fn shared_git_edit_overrides_checkout_and_keeps_custom_prefix() {
    let (_tmp, mut app, _) = fixture();
    let f = app.form.as_mut().unwrap();
    fs::write(
        &f.paths.l1,
        "agents.git.branch_prefix_strategy=\"custom-prefix\"",
    )
    .unwrap();
    fs::write(
        &f.paths.l2,
        "[agents.git]\ncompare_against_upstream=true\nbranch_prefix_strategy=\"none\"",
    )
    .unwrap();
    f.reset(&app.prefs);
    assert!(!f.is_modified());
    assert_eq!(f.fields[5].value().as_str(), Some("custom-prefix"));
    assert_eq!(f.fields[6].value().as_bool(), Some(true));
    f.fields[6].control.activate();
    f.apply(&app.schema).unwrap();
    assert_eq!(f.fields[6].value().as_bool(), Some(false));
    let local = vibe_settings::loader::load_layer(&f.paths.l3).unwrap();
    assert_eq!(
        local["agents"]["git"]["compare_against_upstream"].as_bool(),
        Some(false)
    );
    assert_eq!(f.fields[5].value().as_str(), Some("custom-prefix"));
}
