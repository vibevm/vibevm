//! Command palette actions use the same forms, dry runs and approval paths as keyboard input.
use super::{
    search_everywhere::{Action, Category, Item, Target},
    *,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub(super) fn items(app: &WorkspaceApp) -> Vec<Item> {
    use Action::*;
    let mut list = Vec::new();
    let mut add = |action, en: &str, ru: &str, keys: &str| {
        list.push(Item {
            category: Category::Action,
            target: Target::Action(action),
            title: app.lang.tr(en, ru).into(),
            subtitle: keys.into(),
            aliases: vec![en.into(), ru.into(), keys.into()],
        })
    };
    for (act, en, ru, keys) in [
        (Publish, "Publish package", "Опубликовать пакет", "[2] p"),
        (
            Create,
            "Create Spot repository",
            "Создать Spot-репозиторий",
            "[2] c",
        ),
        (Add, "Add repository", "Добавить репозиторий", "[2] +"),
        (
            Gc,
            "Inspect orphaned Spot posts (GC dry-run)",
            "Предпросмотр очистки Spot (GC)",
            "[2] g",
        ),
        (
            Sync,
            "Sync Git registries",
            "Синхронизировать Git-реестры",
            "[2] S",
        ),
        (
            Refresh,
            "Refresh repositories",
            "Обновить репозитории",
            "[2] r",
        ),
        (Login, "Telegram login", "Войти в Telegram", "[3] l"),
        (
            StartDaemon,
            "Start Telegram daemon",
            "Запустить демон Telegram",
            "[3] D",
        ),
        (
            StopDaemon,
            "Stop Telegram daemon",
            "Остановить демон Telegram",
            "[3] K",
        ),
        (
            Palette,
            "Switch color palette",
            "Сменить цветовую палитру",
            "[5]",
        ),
        (
            Language,
            "Toggle EN/RU language",
            "Переключить язык EN/RU",
            "[5]",
        ),
    ] {
        add(act, en, ru, keys);
    }
    for (screen, en, ru, key) in [
        (
            Screen::Tree,
            "Open Project Tree",
            "Открыть дерево проекта",
            "1",
        ),
        (
            Screen::Repos,
            "Open Repositories",
            "Открыть репозитории",
            "2",
        ),
        (Screen::Network, "Open Network", "Открыть сеть", "3"),
        (
            Screen::Contribute,
            "Open Contribute",
            "Открыть контрибьютор",
            "4",
        ),
        (Screen::Settings, "Open Settings", "Открыть настройки", "5"),
    ] {
        if screen != Screen::Tree || app.tree.is_some() {
            add(
                Open(screen),
                en,
                ru,
                if app.last_screen == Some(screen) {
                    app.lang.tr("Last screen", "Последний экран")
                } else {
                    key
                },
            );
        }
    }
    if app.active == Screen::Tree {
        add(Sort, "Sort tree rows", "Сортировка строк дерева", "F2");
        add(
            Shape,
            "Change tree shape",
            "Изменить вид дерева",
            "F2 · Tab",
        );
        add(
            Mode,
            "Change tree display mode",
            "Режим отображения дерева",
            "F3",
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
    match action {
        Publish | Create | Add | Gc | Sync | Refresh => {
            app.active = Screen::Repos;
            app.repos.activate();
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
            app.active = Screen::Network;
            app.tg.activate();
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
            if !search_providers::jump_setting(app, page, Some(field))? {
                app.unavailable();
            } else if action == Language {
                let _ = settings_screen::handle(&key(KeyCode::Right, KeyModifiers::NONE), app)?;
                return settings_screen::handle(
                    &key(KeyCode::Char('s'), KeyModifiers::CONTROL),
                    app,
                );
            }
        }
        Open(screen) => {
            if screen == Screen::Tree && app.tree.is_none() {
                app.unavailable();
            } else {
                match screen {
                    Screen::Repos => app.repos.activate(),
                    Screen::Network => app.tg.activate(),
                    Screen::Settings => settings_screen::activate(app)?,
                    Screen::Contribute => app.activate_contrib(),
                    Screen::Tree => {}
                }
                app.active = screen;
            }
        }
        Sort | Shape | Mode => {
            if let Some(tree) = &mut app.tree {
                app.active = Screen::Tree;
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
