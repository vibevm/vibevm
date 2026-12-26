#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

fn item(source: &str, repo: &str, kind: &str) -> Row {
    forge::project(&json!({"source":source,"repo":repo,"kind":kind,"number":42,"title":"Fix ../cache: test?","url":"https://github.com/org/ui/issues/42","mine":true,"review_requested":true})).unwrap()
}
fn mixed() -> ViewState {
    ViewState {
        rows: vec![
            Row {
                source: "local".into(),
                ..Default::default()
            },
            item("github", "org/ui", "issue"),
            item("github", "org/api", "pr"),
            item("gitlab", "org/ui", "mr"),
        ],
        ..Default::default()
    }
}

#[test]
fn mixed_preferences_in_every_view() {
    World::run(|w| {
        for (src, repo, preset, count) in [
            ("github", "org/ui", "issues", 1),
            ("github", "org/ui", "prs", 0),
            ("github", "org/api", "prs", 1),
            ("gitlab", "org/ui", "prs", 1),
        ] {
            w.set("tasks.default_source", src);
            w.set("tasks.default_view_preset", preset);
            w.set(
                "tasks.default_filter_selections",
                &format!("{{repositories=[\"{repo}\"]}}"),
            );
            let mut view = mixed();
            view.defaults(&w.raw());
            for mode in 0..4 {
                view.mode = mode;
                let visible = view.visible();
                assert_eq!(visible.len(), count);
                for row in visible {
                    assert_eq!(row.source, src);
                    assert_eq!(row.tracker.repo, repo);
                    assert_eq!(row.tracker.pr, preset == "prs");
                }
            }
        }
    });
}

#[test]
fn bilingual_switches_and_launch() {
    let tmp = tempfile::tempdir().unwrap();
    for (lang, source, preset) in [(UiLang::En, 's', 'f'), (UiLang::Ru, 'ы', 'а')] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
        app.lang = lang;
        app.roster.fixture = true;
        app.roster.tasks_active = true;
        app.roster.tasks = mixed();
        for c in [source, preset] {
            app.agent_input(KeyEvent::new(K::Char(c), M::NONE), false);
        }
        assert_eq!(app.roster.tasks.visible().len(), 1);
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
        draw(buf.area, &mut buf, &app.roster.tasks, &app.theme, lang);
        let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
        assert!(
            text.contains(lang.tr("S source: github", "Ы источник: github")),
            "{text}"
        );
        for (kind, reference) in [("issue", "task"), ("pr", "pr")] {
            app.roster.tasks_active = true;
            app.roster.tasks = ViewState {
                rows: vec![item("github", "org/ui", kind)],
                ..Default::default()
            };
            app.agent_input(KeyEvent::new(K::Enter, M::NONE), false);
            let dialog = app.roster.pult.new_dialog.take().unwrap();
            assert!(
                dialog
                    .task
                    .starts_with(&format!("{reference}:42 Fix ../cache: test?"))
            );
            assert!(dialog.task.contains("github · org/ui"));
            assert_eq!(dialog.branch, format!("{reference}/42-fix-cache-test"));
        }
    }
}

#[test]
fn attached_checkout_wins_only_for_matching_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q", "-b", "pr/42-fix-cache-test"]);
    git(&["remote", "add", "origin", "https://github.com/org/ui.git"]);
    assert!(item("github", "org/api", "pr").attached(root).is_none());
    for lang in [UiLang::En, UiLang::Ru] {
        let row = item("github", "org/ui", "pr");
        assert_eq!(row.attached(root).as_deref(), Some(root));
        let mut app = WorkspaceApp::new(Screen::Agents, None, root.into(), None, true);
        app.lang = lang;
        app.roster.fixture = true;
        app.roster.tasks_active = true;
        app.roster.tasks.rows.push(row);
        app.agent_input(KeyEvent::new(K::Enter, M::NONE), false);
        assert!(!app.roster.tasks_active);
        assert!(app.roster.pult.new_dialog.is_none());
    }
}
