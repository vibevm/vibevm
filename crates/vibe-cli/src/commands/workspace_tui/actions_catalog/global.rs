#![deny(unsafe_code)]
use super::*;
use crate::commands::{prefs::tui::catalogue::PREFS_ACTIONS, tree::tui::input::TREE_ACTIONS};
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_EVERYWHERE,"core";
    "agents.next-waiting","Next waiting agent","Следующий ждущий","`,ё",Safe;
    "agents.prev-waiting","Previous waiting agent","Предыдущий ждущий","~,Ё",Safe;
    "agents.launch.claude","Launch Claude","Запустить Claude","",Safe;
    "agents.launch.codex","Launch Codex","Запустить Codex","",Safe;
    "agents.launch.opencode","Launch OpenCode","Запустить OpenCode","",Safe;
    "agents.launch.qwen","Launch Qwen","Запустить Qwen","",Safe;
    "agents.launch.hermes","Launch Hermes","Запустить Hermes","",Safe;
    "agents.launch.pi","Launch Pi","Запустить Pi","",Safe;
    "agents.launch.agy","Launch Agy","Запустить Agy","",Safe;
    }
    for (screen, id, en, ru) in [
        (
            Screen::Agents,
            "screen.agents",
            "Open Agents",
            "Открыть агентов",
        ),
        (
            Screen::Projects,
            "cycle",
            "Cycle project screens",
            "Сменить экран проектов",
        ),
        (Screen::Files, "screen.files", "Open Files", "Открыть файлы"),
        (
            Screen::Commit,
            "screen.commit",
            "Open Commit screen",
            "Открыть экран коммита",
        ),
        (
            Screen::Log,
            "screen.log",
            "Open Git Log",
            "Открыть историю Git",
        ),
        (
            Screen::Worktrees,
            "screen.worktrees",
            "Open Worktrees",
            "Открыть рабочие деревья",
        ),
        (
            Screen::Tree,
            "screen.tree",
            "Open Project Tree",
            "Открыть дерево проекта",
        ),
        (
            Screen::Repos,
            "screen.repos",
            "Open Repositories",
            "Открыть репозитории",
        ),
        (
            Screen::Network,
            "screen.network",
            "Open Network",
            "Открыть сеть",
        ),
        (
            Screen::Settings,
            "screen.settings",
            "Open Settings screen",
            "Открыть экран настроек",
        ),
    ] {
        let d = screen.digit();
        let keys = format!("{d},Alt+{d}");
        b.add(
            &SCOPE_EVERYWHERE,
            "core",
            id,
            en,
            ru,
            &keys,
            Capability::Safe,
        );
    }
    rows! {b,SCOPE_EVERYWHERE,"core";
    "return","Return to previous screen","Вернуться на предыдущий экран","Alt+Backspace,Alt+Left",Safe;
    "next","Next screen","Следующий экран","F4",Safe;
    "containing","Jump to containing worktree","Перейти к содержащему рабочему дереву","Alt+W",Safe;
    "screen.projects","Open Projects","Открыть проекты","Shift+1",Safe;
    "screen.bookmarks","Open Bookmarks","Открыть закладки","Shift+2",Safe;
    "screen.contributions","Open Contributions","Открыть публикации","Shift+3",Safe;
    "palette","Command palette","Палитра команд","",Safe;
    "search","Search Everywhere","Поиск везде","F1,Ctrl+P,Ctrl+Shift+P,DoubleShift",Safe;
    "shortcuts","Keyboard Shortcuts","Сочетания клавиш","?",Safe;
    "settings","Open Settings","Открыть настройки","F9",Safe;
    "zen","Toggle workspace full screen","Переключить полноэкранный режим рабочей области","F11,Ctrl+Shift+Z,Alt+Z,Alt+Shift+Z",Safe;
    "commit","Open Commit or focus message","Открыть коммит или перейти к сообщению","Ctrl+K",Safe;
    "subshell","Launch subshell","Открыть командную оболочку","Ctrl+O",Safe;
    }
    rows! {b,SCOPE_WORKTREE_TABS,"core";
    "subtab.worktrees","Select Worktrees","Выбрать рабочие деревья","Shift+1",Safe;
    "screen.branches","Open Branches","Открыть ветки","Shift+2",Safe;
    }
    rows! {b,SCOPE_PICKER,"core";
    "picker","Open project picker","Выбрать проект","Ctrl+O",Safe;
    }
    rows! {b,SCOPE_EVERYWHERE,"core";
    "cache","Open Local Cache","Открыть локальный кэш","C",Safe;
    "back","Close overlay or go back","Закрыть окно или вернуться","Ctrl+W",Safe;
    "quit","Quit workspace","Выйти из рабочего пространства","q,F10",Safe;
    }
    let tree = b.order.len();
    for a in TREE_ACTIONS {
        let id = a.addr.trim_start_matches("action://vibe.tree/");
        let ru = match id {
            "ordering.cycle" => "Сменить сортировку",
            "mode.cycle" => "Сменить режим отображения",
            "priority.swap" => "Сменить приоритет статических и динамических зависимостей",
            "fold.toggle" => "Свернуть или развернуть узел",
            "fold.all" => "Свернуть или развернуть всё",
            "card.open" => "Открыть сведения",
            "tab.next" => "Следующая вкладка",
            "tab.prev" => "Предыдущая вкладка",
            "quit" => "Выйти",
            _ => unreachable!(),
        };
        b.add(
            &SCOPE_TREE,
            "vibe.tree",
            id,
            a.name,
            ru,
            if a.key == "F" { "Shift+F" } else { a.key },
            a.capability,
        );
    }
    rows! {b,SCOPE_TREE,"vibe.tree";
    "sort","Sort and shape menu","Сортировка и форма дерева","F2",Safe;
    "mode","Display mode menu","Меню режимов отображения","F3",Safe;
    "copy","Copy Markdown","Копировать Markdown","F6",Safe;
    "copy.settings","Copy settings","Настройки копирования","Shift+F6",Safe;
    "repos","Open in Repositories","Открыть в репозиториях","g",Safe;
    "origin","Jump to originating worktree","Перейти к исходному рабочему дереву","Alt+5",Safe;
    "pan.left","Pan left","Прокрутить влево","Left",Safe;
    "pan.right","Pan right","Прокрутить вправо","Right",Safe;
    "up","Previous row","Предыдущая строка","Up",Safe;
    "down","Next row","Следующая строка","Down",Safe;
    "confirm","Confirm exit","Подтвердить выход","Esc",Safe;
    }
    b.order[tree..].sort_by_key(|a| match a.name() {
        "up" | "down" | "pan.left" | "pan.right" => 0,
        "tab.next" | "tab.prev" | "repos" | "origin" => 1,
        "confirm" | "quit" => 3,
        _ => 2,
    });
    let settings = b.order.len();
    for a in PREFS_ACTIONS {
        let id = a.addr.trim_start_matches("action://vibe.prefs/");
        let ru = match id {
            "page.open" => "Открыть страницу",
            "apply" => "Применить",
            "reset" => "Сбросить изменения",
            "search" => "Поиск настроек",
            "lint" => "Проверить все слои",
            "layer.next" => "Сменить слой записи",
            "provenance.toggle" => "Показать или скрыть источник значения",
            "quit" => "Выйти",
            _ => unreachable!(),
        };
        b.add(
            &SCOPE_SETTINGS,
            "vibe.prefs",
            id,
            a.name,
            ru,
            a.key,
            a.capability,
        );
    }
    rows! {b,SCOPE_SETTINGS,"vibe.prefs";
    "preset","Match preset","Подобрать профиль","m",Mutating;
    "clear","Clear at write layer","Очистить в слое записи","x",Dangerous;
    "up","Previous setting","Предыдущая настройка","Up",Safe;
    "down","Next setting","Следующая настройка","Down",Safe;
    "fold","Fold section","Свернуть раздел","Left",Safe;
    "expand","Expand section","Развернуть раздел","Right,Space",Safe;
    "focus","Switch focus","Сменить фокус","Tab,BackTab",Safe;
    }
    rows! {b,SCOPE_SETTINGS_KEYBOARD,"vibe.prefs";
    "keyboard.assistant","Keyboard layout assistant","Помощник раскладки клавиатуры","Enter",Safe;
    "keyboard.probe","Terminal key probe","Проверка клавиш терминала","t",Safe;
    }
    b.order[settings..].sort_by_key(|a| match a.name() {
        "up" | "down" | "fold" | "expand" | "focus" => 0,
        "page.open" | "search" => 1,
        "quit" => 3,
        _ => 2,
    });
    for (group, id, keys) in [
        ("tree", "tab.next", "Shift+Right"),
        ("tree", "tab.prev", "Shift+Left"),
        ("prefs", "apply", "Ctrl+S"),
        ("prefs", "layer.next", "Ctrl+L"),
        ("prefs", "lint", "F5,C"),
        ("prefs", "provenance.toggle", "p"),
    ] {
        let addr = ActionAddr::new(format!("vibe.{group}"), id).unwrap();
        for key in keys.split(',') {
            b.keymap.bind(
                [vibe_actions::Key::parse(key).unwrap()],
                addr.clone(),
                Default::default(),
                BUILTIN_DEFAULT_WEIGHT,
            );
        }
    }
}
