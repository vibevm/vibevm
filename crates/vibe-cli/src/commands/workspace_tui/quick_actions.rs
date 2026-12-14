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
            KeyboardAssistant,
            "Keyboard Layout Assistant",
            "Помощник раскладки",
            "KeyboardAssistant · 0 Settings",
        ),
        (
            TerminalKeyProbe,
            "Test terminal keys",
            "Проверить клавиши терминала",
            "TerminalKeyProbe · 0 Settings",
        ),
        (
            SlotOpenDual,
            "Open in Files",
            "Открыть в Файлах",
            "Shift+F3",
        ),
        (SlotRelabel, "Rename / relabel", "Имя / метка", "Shift+F6"),
        (
            SlotPurge,
            "Purge permanently",
            "Удалить навсегда",
            "Shift+F8 / Shift+Delete",
        ),
        (SlotMoreColumns, "More columns", "Больше колонок", "Alt+>"),
        (SlotFewerColumns, "Fewer columns", "Меньше колонок", "Alt+<"),
        (
            SlotVirtualPlaces,
            "Virtual places",
            "Виртуальные места",
            "Ctrl+\\",
        ),
        (
            ToggleShellMode,
            "Toggle Zen / Full",
            "Полный режим / Дзен",
            "F11",
        ),
        (Publish, "Publish package", "Опубликовать пакет", "[8] p"),
        (
            Create,
            "Create Spot repository",
            "Создать Spot-репозиторий",
            "[8] c",
        ),
        (Add, "Add repository", "Добавить репозиторий", "[8] +"),
        (
            Gc,
            "Inspect orphaned Spot posts (GC dry-run)",
            "Предпросмотр очистки Spot (GC)",
            "[8] g",
        ),
        (
            Sync,
            "Sync Git registries",
            "Синхронизировать Git-реестры",
            "[8] S",
        ),
        (
            Refresh,
            "Refresh repositories",
            "Обновить репозитории",
            "[8] r",
        ),
        (Login, "Telegram login", "Войти в Telegram", "[9] l"),
        (
            StartDaemon,
            "Start Telegram daemon",
            "Запустить демон Telegram",
            "[9] D",
        ),
        (
            StopDaemon,
            "Stop Telegram daemon",
            "Остановить демон Telegram",
            "[9] K",
        ),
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
        (
            ToggleWorktreeFamily,
            "Toggle worktree family",
            "Переключить семейства",
        ),
        (
            ToggleWorktreeColor,
            "Toggle worktree colors",
            "Переключить цвета деревьев",
        ),
        (
            ToggleWorktreeTreemapMetric,
            "Toggle treemap area (Disk / Family)",
            "Переключить площадь карты (Диск / Семья)",
        ),
        (
            WorktreeNewChild,
            "Create child worktree",
            "Создать дочернее дерево",
        ),
    ] {
        add(act, en, ru, "[5]");
    }
    for screen in Screen::ORDER {
        let en = format!("Open {}", screen.label(UiLang::En, false));
        let ru = format!("Открыть {}", screen.label(UiLang::Ru, false));
        let key = match screen {
            Screen::Projects => "Shift+1".into(),
            Screen::Bookmarks => "Shift+2".into(),
            Screen::Contribute => "Shift+3".into(),
            _ => screen.digit().to_string(),
        };
        if screen != Screen::Tree || app.tree.is_some() {
            add(
                Open(screen),
                &en,
                &ru,
                if app.last_screen == Some(screen) {
                    app.lang.tr("Last screen", "Последний экран")
                } else {
                    &key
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
    if !app.allow_action(&action) {
        return Ok(app.inspection_only());
    }
    match action {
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
