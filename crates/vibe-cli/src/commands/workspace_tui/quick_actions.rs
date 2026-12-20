#![deny(unsafe_code)]
//! Command palette actions use the same forms, dry runs and approval paths as keyboard input.
use super::{
    search_everywhere::{Action, Category, Item, Target},
    *,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use search_everywhere::CatalogAction;

pub(super) fn items(app: &WorkspaceApp) -> Vec<Item> {
    use Action::*;
    use file_edit_session::SessionEditor;
    let editor = app.file_edit.as_ref().map(|s| {
        (
            match s.editor {
                SessionEditor::Markdown(_) => "vibe.markdown.editor",
                SessionEditor::Source(_) => "vibe.editor",
            },
            s.search_paths(app.lang),
        )
    });
    let context = editor
        .as_ref()
        .map(|_| actions_catalog::WorkspaceActionCtx::live(app));
    let mut entries: std::collections::HashMap<_, _> =
        shortcuts_view::ShortcutsView::action_entries(app)
            .into_iter()
            .map(|e| (e.addr.clone(), e))
            .collect();
    let mut list: Vec<_> = app
        .actions
        .order
        .iter()
        .map(|addr| {
            let mut e = entries.remove(addr).expect("registered shortcut");
            let mut aliases = vec![
                app.actions.label_en_ru(addr, UiLang::En).0,
                app.actions.label_en_ru(addr, UiLang::Ru).0,
            ];
            aliases.extend_from_slice(
                app.actions
                    .registry
                    .get(addr)
                    .unwrap()
                    .search_meta()
                    .synonyms(),
            );
            let active = editor
                .as_ref()
                .filter(|(group, _)| addr.group() == *group || addr.group() == "vibe.editor.shell");
            if let (Some((_, paths)), Some(context)) = (active, context.as_ref()) {
                aliases.push(addr.name().to_owned());
                // Ribbon commands can execute by address even with no key assigned.
                if e.bindings.is_empty()
                    && (paths.contains_key(&addr.to_string()) || addr.name() == "all.commands")
                    && app
                        .actions
                        .registry
                        .get(addr)
                        .unwrap()
                        .evaluate(context)
                        .enabled
                {
                    e.disabled = false;
                    e.note.clear();
                }
            }
            let title = if addr.group() == "core" && addr.name() == "shortcuts" {
                app.lang.tr("Keyboard shortcuts", "Сочетания клавиш").into()
            } else {
                e.name
            };
            let subtitle = if addr.group() == "vibe.prefs"
                && matches!(addr.name(), "keyboard.assistant" | "keyboard.probe")
            {
                let path = app.lang.tr(
                    "Settings · Keyboard → Terminal keys",
                    "Настройки · Клавиатура → Клавиши терминала",
                );
                format!("{} · {} · {path}", e.keys, e.scope)
            } else if e.keys.is_empty() {
                e.scope
            } else {
                format!("{} · {}", e.keys, e.scope)
            };
            Item {
                category: Category::Action,
                title,
                subtitle,
                aliases,
                target: Target::Action(Catalog(CatalogAction {
                    editor: active.map(|(_, paths)| search_everywhere::EditorCommand {
                        shortcut: e
                            .bindings
                            .first()
                            .cloned()
                            .unwrap_or_default()
                            .replace("+Left", "+←")
                            .replace("+Right", "+→")
                            .replace("+Up", "+↑")
                            .replace("+Down", "+↓"),
                        ribbon_path: paths.get(&addr.to_string()).cloned().unwrap_or_default(),
                    }),
                    addr: e.addr,
                    group: e.group,
                    disabled: e.disabled,
                    note: e.note,
                    bindings: e.bindings,
                })),
            }
        })
        .collect();
    let mut add = |action, en: &str, ru: &str, keys: &str| {
        if !app.allow_action(&action) {
            return;
        }
        list.push(Item {
            category: Category::Action,
            target: Target::Action(action),
            title: app.lang.tr(en, ru).into(),
            subtitle: keys.into(),
            aliases: vec![en.into(), ru.into(), keys.into()],
        })
    };
    for (act, en, ru, keys) in [
        (
            Palette,
            "Switch color palette",
            "Сменить цветовую палитру",
            "[0]",
        ),
        (
            Language,
            "Toggle EN/RU language",
            "Переключить язык EN/RU",
            "[0]",
        ),
    ] {
        add(act, en, ru, keys);
    }
    use super::search_everywhere::WorktreeView::*;
    for (act, en, ru) in [
        (
            SetWorktreeView(List),
            "Worktrees: list",
            "Рабочие деревья: список",
        ),
        (
            SetWorktreeView(Bricks),
            "Worktrees: bricks",
            "Рабочие деревья: плитки",
        ),
        (
            SetWorktreeView(Treemap),
            "Worktrees: treemap",
            "Рабочие деревья: карта",
        ),
    ] {
        add(act, en, ru, "[5]");
    }
    if app.active == Screen::Tree {
        add(
            Shape,
            "Change tree shape",
            "Изменить вид дерева",
            "F2 · Tab",
        );
    }
    list
}
fn key(code: KeyCode, mods: KeyModifiers) -> Event {
    Event::Key(KeyEvent::new(code, mods))
}
pub(super) fn run(app: &mut WorkspaceApp, action: Action) -> Result<Control<AppEvent>> {
    use Action::*;
    use repos::actions::ActionKind as R;
    if !app.allow_action(&action) {
        return Ok(app.inspection_only());
    }
    match action {
        Catalog(entry) => return shortcuts_view::run_action(app, &entry.addr, entry.group == 2),
        ReturnPrevious => {
            if app.return_stack.is_empty() {
                app.worktree_notice("Nothing to return to");
            } else {
                app.return_to_previous_frame();
            }
        }
        WorktreeRecover => recover_worktree(app)?,
        KeyboardAssistant => app.keyboard_modal = Some(keyboard_modal::KeyboardModal::assistant()),
        TerminalKeyProbe => app.keyboard_modal = Some(keyboard_modal::KeyboardModal::key_probe()),
        SlotOpenDual | SlotRelabel | SlotPurge | SlotMoreColumns | SlotFewerColumns
        | SlotVirtualPlaces => {
            if !app.active.is_slot_screen() {
                app.worktree_notice("Open Files or Worktrees first");
            } else {
                let (code, mods) = match action {
                    SlotOpenDual => (KeyCode::F(3), KeyModifiers::SHIFT),
                    SlotRelabel => (KeyCode::F(6), KeyModifiers::SHIFT),
                    SlotPurge => (KeyCode::F(8), KeyModifiers::SHIFT),
                    SlotMoreColumns => (KeyCode::Char('>'), KeyModifiers::ALT),
                    SlotFewerColumns => (KeyCode::Char('<'), KeyModifiers::ALT),
                    _ => (KeyCode::Char('\\'), KeyModifiers::CONTROL),
                };
                return shell::handle(&key(code, mods), app);
            }
        }
        Publish | Create | Add | Gc | Sync | Refresh => {
            if !app.navigate(Screen::Repos, NavIntent::Plain) {
                return Ok(Control::Changed);
            }
            if action == Refresh {
                return shell::handle(&key(KeyCode::Char('r'), KeyModifiers::NONE), app);
            }
            let kind = match action {
                Publish => R::Publish,
                Create => R::CreateSpot,
                Add => R::Add,
                Gc => R::Gc,
                _ => R::Sync,
            };
            if !app.repos.quick_action(kind, app.lang) {
                app.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                    app.lang.tr(
                        "Select an eligible repository first",
                        "Сначала выберите подходящий репозиторий",
                    ),
                    crate::commands::tree::tui::ui::ToastKind::Info,
                    std::time::Duration::from_secs(4),
                ));
            }
            if let Some(a) = app.repos.take_action() {
                return Ok(app.submit(PendingAction::Repo(a)));
            }
        }
        Login | StartDaemon | StopDaemon => {
            if !app.navigate(Screen::Network, NavIntent::Plain) {
                return Ok(Control::Changed);
            }
            let c = match action {
                Login => 'l',
                StartDaemon => 'D',
                _ => 'K',
            };
            return shell::handle(&key(KeyCode::Char(c), KeyModifiers::NONE), app);
        }
        Palette | Language => {
            let (page, field) = if action == Palette {
                ("vibe.prefs.appearance.palette", "vibe.tree.palette")
            } else {
                ("vibe.prefs.appearance.language", "vibe.ui.language")
            };
            if !app.navigate(
                Screen::Settings,
                NavIntent::Select(Target::Setting {
                    page: page.into(),
                    key: Some(field.into()),
                }),
            ) {
                app.unavailable();
            } else if action == Language {
                let _ = settings_screen::handle(&key(KeyCode::Right, KeyModifiers::NONE), app)?;
                return settings_screen::handle(
                    &key(KeyCode::Char('s'), KeyModifiers::CONTROL),
                    app,
                );
            }
        }
        SetWorktreeView(_)
        | ToggleWorktreeFamily
        | ToggleWorktreeColor
        | ToggleWorktreeTreemapMetric
        | WorktreeNewChild => {
            if app.navigate(Screen::Worktrees, NavIntent::Plain) {
                app.worktree_quick_action(action);
            }
        }
        ToggleShellMode => app.toggle_mode(),
        Open(screen) => {
            app.navigate(screen, NavIntent::Plain);
        }
        Sort | Shape | Mode => {
            if app.navigate(Screen::Tree, NavIntent::Plain)
                && let Some(tree) = &mut app.tree
            {
                let code = if action == Mode { 3 } else { 2 };
                let _ = crate::commands::tree::tui::input::handle(
                    &key(KeyCode::F(code), KeyModifiers::NONE),
                    tree,
                )?;
                if action == Shape
                    && let Some(menu) = &mut tree.menu
                {
                    menu.focus_next_group();
                }
            }
        }
    }
    Ok(Control::Changed)
}

fn recover_worktree(app: &mut WorkspaceApp) -> Result<()> {
    use vibe_wt::{
        WtCommand, WtEnv,
        recover::{Verdict, resolve},
    };
    let common = app.worktrees.common_dir().cloned().or_else(|| {
        app.checkouts
            .containing(&app.root)
            .map(|r| r.common.clone())
    });
    let missing = !app.root.is_dir();
    let surviving = if missing {
        common.as_ref().and_then(|common| {
            let common_str = common.to_string_lossy();
            let out = vibe_wt::git::run_git(
                common,
                &[
                    "--git-dir",
                    &common_str,
                    "--no-optional-locks",
                    "worktree",
                    "list",
                    "--porcelain",
                    "-z",
                ],
                &[],
                None,
            )
            .ok()?;
            if !out.success {
                return None;
            }
            // Git lists the primary first. Verify membership rather than trusting stale paths.
            vibe_wt::parse_worktree_porcelain_z(&out.stdout)
                .into_iter()
                .find(|wt| {
                    !wt.is_bare
                        && wt.path.is_dir()
                        && vibe_wt::git::run_git(
                            &wt.path,
                            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                            &[],
                            None,
                        )
                        .is_ok_and(|o| {
                            o.success
                                && std::fs::canonicalize(o.stdout_trimmed()).ok()
                                    == std::fs::canonicalize(common).ok()
                        })
                })
                .map(|wt| wt.path)
        })
    } else {
        None
    };
    let mut hints = WtEnv::empty();
    hints.shell_cwd = Some(app.root.clone());
    hints.repo_root_hint = common.clone();
    let result = if !missing {
        resolve(
            Some(&app.root),
            &WtEnv::empty(),
            common.as_deref(),
            &WtCommand::Recover,
            true,
        )
    } else if let Some(path) = &surviving {
        resolve(
            Some(path),
            &WtEnv::empty(),
            common.as_deref(),
            &WtCommand::Recover,
            true,
        )
    } else {
        resolve(None, &hints, None, &WtCommand::Recover, true)
    };
    match result {
        Ok(Verdict::Ready(p)) if !missing => {
            app.worktree_notice(&format!("Worktree directory is healthy: {}", p.display()))
        }
        Ok(Verdict::Ready(_)) if surviving.is_none() => app
            .worktree_notice("Current worktree directory is missing; no surviving worktree found"),
        Ok(Verdict::Ready(p) | Verdict::Recovered(p) | Verdict::RecoverAndStop(p)) => {
            app.rebind_removed_project(&p)?;
            app.refresh_worktrees(None);
            app.refresh_header_coords();
            app.worktree_notice(&format!("Recovered to {}", p.display()));
        }
        Err(e) => app.worktree_notice(&format!("Worktree recovery failed: {e}")),
    }
    Ok(())
}

pub(super) fn undo_hint(l: UiLang) -> &'static str {
    l.tr(
        "Ctrl+Z · Undo last worktree operation",
        "Ctrl+Z · Отменить последнюю операцию",
    )
}

#[cfg(test)]
pub(super) fn assert_clean_label(text: &str) {
    for leak in [
        "vwt recover",
        "vwt undo",
        "vwt:",
        "TerminalKeyProbe",
        "KeyboardAssistant",
        "+wtui",
    ] {
        assert!(!text.contains(leak), "{text}");
    }
}

#[test]
fn bilingual_search_labels_and_shortcuts() {
    let mut app = WorkspaceApp::new(Screen::Files, None, "/tmp/demo".into(), None, true);
    for lang in [UiLang::En, UiLang::Ru] {
        app.lang = lang;
        let entries = items(&app);
        assert!(entries.iter().any(|i| i.title
            == lang.tr("Keyboard shortcuts", "Сочетания клавиш")
            && i.subtitle.starts_with('?')
            && matches!(&i.target, Target::Action(Action::Catalog(e)) if e.addr.name()=="shortcuts")));
        for item in entries {
            assert_clean_label(&item.title);
            assert_clean_label(&item.subtitle);
            for alias in item.aliases {
                assert_clean_label(&alias);
            }
        }
    }
}
