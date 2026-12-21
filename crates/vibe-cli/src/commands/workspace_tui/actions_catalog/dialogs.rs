#![deny(unsafe_code)]
use super::*;
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_MODALS,"vibe.modals";
        "next", "Next item", "Следующий элемент", "Tab,Down", Safe;
        "prev", "Previous item", "Предыдущий элемент", "BackTab,Up", Safe;
        "left", "Previous option", "Предыдущий вариант", "Left", Safe;
        "right", "Next option", "Следующий вариант", "Right", Safe;
        "page.up", "Scroll up", "Прокрутить вверх", "PageUp", Safe;
        "page.down", "Scroll down", "Прокрутить вниз", "PageDown", Safe;
        "confirm", "Confirm selection", "Подтвердить выбор", "Enter", Safe;
        "help", "Close keyboard shortcuts", "Закрыть сочетания клавиш", "?", Safe;
        "auto", "Detect keyboard layout", "Определить раскладку клавиатуры", "a", Safe;
        "close", "Close dialog", "Закрыть диалог", "Esc", Safe;
    }
    rows! {b,SCOPE_MODALS_SEARCH,"vibe.modals.search";
        "first", "First result", "Первый результат", "Home", Safe;
        "last", "Last result", "Последний результат", "End", Safe;
        "next", "Next category", "Следующая категория", "Tab", Safe;
        "prev", "Previous category", "Предыдущая категория", "BackTab", Safe;
        "tree", "Open result in Tree", "Открыть результат в дереве", "Alt+Enter", Safe;
        "clear", "Clear query", "Очистить запрос", "Ctrl+U", Safe;
        "erase", "Erase character", "Удалить символ", "Backspace", Safe;
    }
    rows! {b,SCOPE_MODALS_CACHE,"vibe.modals.cache";
        "select", "Select entry", "Выбрать запись", "Space", Safe;
        "all", "Select all", "Выбрать всё", "a", Safe;
        "none", "Clear selection", "Снять выделение", "u", Safe;
        "delete", "Clear selected cache", "Очистить выбранный кэш", "d", Dangerous;
        "warm", "Warm cache", "Прогреть кэш", "w", Mutating;
        "restore", "Restore from cache", "Восстановить из кэша", "R", Mutating;
        "reload", "Reload cache", "Обновить кэш", "r", Safe;
    }
    rows! {b,SCOPE_MODALS_CHANGES,"vibe.modals.changes";
        "mark", "Mark change", "Отметить изменение", "Space,Insert", Safe;
        "all", "Select all changes", "Выбрать все изменения", "a,+", Safe;
        "none", "Clear selection", "Снять выделение", "n,-", Safe;
        "filter", "Filter changes", "Фильтр изменений", "/", Safe;
        "diff", "View changes", "Просмотреть изменения", "d", Safe;
        "refresh", "Refresh changes", "Обновить изменения", "r", Safe;
    }
    rows! {b,SCOPE_MODALS_MERGE,"vibe.modals.merge";
        "method", "Switch merge method", "Сменить способ слияния", "Left,Right,t", Safe;
        "changes", "Review changes", "Просмотреть изменения", "c", Safe;
    }
    rows! {b,SCOPE_MODALS_PUSH,"vibe.modals.push";
        "force", "Toggle force with lease", "Переключить принудительную отправку с проверкой", "Space", Dangerous;
    }
    rows! {b,SCOPE_MODALS_SHARE,"vibe.modals.share";
        "one", "First sharing option", "Первый вариант отправки", "1", Safe;
        "two", "Second sharing option", "Второй вариант отправки", "2", Safe;
        "three", "Third sharing option", "Третий вариант отправки", "3", Safe;
        "copy", "Copy shared link", "Копировать ссылку", "Enter,c", Safe;
    }
    rows! {b,SCOPE_MODALS_FIND,"vibe.modals.find";
        "field", "Switch replace field", "Сменить поле замены", "Tab", Safe;
        "next", "Next match", "Следующее совпадение", "Enter,F3", Safe;
        "prev", "Previous match", "Предыдущее совпадение", "Shift+F3,Up", Safe;
        "all", "Replace all", "Заменить всё", "Alt+A", Mutating;
        "save", "Save file", "Сохранить файл", "F2,Ctrl+S", Mutating;
        "close", "Close search", "Закрыть поиск", "F10,Esc", Safe;
    }
    rows! {b,SCOPE_MODALS_PROMPT,"vibe.modals.prompt";
        "save", "Save changes", "Сохранить изменения", "s", Mutating;
        "discard", "Discard changes", "Отбросить изменения", "d", Dangerous;
        "cancel", "Cancel closing", "Отменить закрытие", "c,Esc", Safe;
    }
    rows! {b,SCOPE_FILES_VIEWER,"vibe.files.viewer";
        "blame.toggle", "Toggle line blame", "Авторство строк", "b", Safe;
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "goto", "Go to position", "Перейти к позиции", "F5", Safe;
        "find", "Find text", "Найти текст", "F7,/", Safe;
        "next", "Next match", "Следующее совпадение", "n", Safe;
        "prev", "Previous match", "Предыдущее совпадение", "N", Safe;
        "wrap", "Toggle wrapping", "Переключить перенос", "F2", Safe;
        "hex", "Hexadecimal mode", "Шестнадцатеричный режим", "F4", Safe;
        "lines", "Toggle line numbers", "Переключить номера строк", "F8", Safe;
        "close", "Close viewer", "Закрыть просмотр", "F3,F10,Esc,q", Safe;
    }
    rows! {b,SCOPE_FILES_DIFF,"vibe.files.diff";
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "first", "First row", "Первая строка", "Home", Safe;
        "last", "Last row", "Последняя строка", "End", Safe;
        "next", "Next difference", "Следующее различие", "n,F7", Safe;
        "prev", "Previous difference", "Предыдущее различие", "p,F6", Safe;
        "mode", "Toggle comparison mode", "Сменить режим сравнения", "f,F2", Safe;
        "close", "Close comparison", "Закрыть сравнение", "Esc,F10,q", Safe;
    }
    rows! {b,SCOPE_FILES_ARCHIVE,"vibe.files.archive";
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "open", "Open archive entry", "Открыть запись архива", "Enter", Safe;
        "view", "View archive entry", "Просмотреть файл архива", "F3", Safe;
        "extract", "Extract files", "Извлечь файлы", "F5", Mutating;
        "close", "Close archive", "Закрыть архив", "Esc,F10", Safe;
    }
    rows! {b,SCOPE_FILES_FIND,"vibe.files.find";
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "field", "Switch field", "Сменить поле", "Tab,BackTab", Safe;
        "search", "Start file search", "Начать поиск файлов", "F7", Safe;
        "open", "Open search result", "Открыть результат поиска", "Enter", Safe;
        "view", "View result", "Просмотреть результат", "F3", Safe;
        "edit", "Edit result", "Изменить найденный файл", "F4", Safe;
        "panel", "Send results to panel", "Вывести результаты на панель", "F5", Safe;
        "close", "Close file search", "Закрыть поиск файлов", "Esc,F10", Safe;
    }
    rows! {b,SCOPE_FILES_PANELIZE,"vibe.files.panelize";
        "run", "Run panel command", "Выполнить команду панели", "Enter", Safe;
        "save", "Save command", "Сохранить команду", "s", Mutating;
        "delete", "Delete command", "Удалить команду", "Delete", Dangerous;
    }
    rows! {b,SCOPE_COMMIT_RESOLVER,"vibe.commit.resolver";
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "start", "Scroll to line start", "К началу строки", "Home", Safe;
        "left", "Left pane", "Левая панель", "Left,h", Safe;
        "right", "Right pane", "Правая панель", "Right,l", Safe;
        "next", "Next conflict", "Следующий конфликт", "n,]", Safe;
        "prev", "Previous conflict", "Предыдущий конфликт", "p,[", Safe;
        "switch", "Switch pane", "Сменить панель", "s,Tab", Safe;
        "ours", "Accept ours", "Принять наши изменения", "1,a,o", Mutating;
        "theirs", "Accept theirs", "Принять их изменения", "2,b,t", Mutating;
        "both", "Accept both", "Принять оба варианта", "3", Mutating;
        "auto", "Resolve automatically", "Разрешить автоматически", "A", Mutating;
        "edit", "Edit result", "Изменить результат", "e", Safe;
        "finish", "Finish editing", "Завершить правку", "Ctrl+E", Safe;
        "save", "Save resolution", "Сохранить решение", "Ctrl+S,Enter", Mutating;
        "cancel", "Cancel resolution", "Отменить разрешение", "Esc", Safe;
    }
    rows! {b,SCOPE_LOG_RESET,"vibe.log.reset";
        "soft", "Soft reset", "Мягкий сброс", "1,s", Safe;
        "mixed", "Mixed reset", "Смешанный сброс", "2,m", Safe;
        "hard", "Hard reset", "Жёсткий сброс", "3,h", Dangerous;
        "force", "Toggle forced reset", "Переключить принудительный сброс", "Space", Dangerous;
    }
    rows! {b,SCOPE_LOG_REBASE,"vibe.log.rebase";
        "previous", "Previous step", "Предыдущий шаг", "Up", Safe;
        "next", "Next step", "Следующий шаг", "Down", Safe;
        "preview", "Preview rebase", "Предпросмотр перебазирования", "Tab", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "up", "Move commit up", "Сдвинуть коммит вверх", "Shift+Up,Alt+Up,K", Safe;
        "down", "Move commit down", "Сдвинуть коммит вниз", "Shift+Down,Alt+Down,J", Safe;
        "action", "Change rebase action", "Сменить действие перебазирования", "Enter,Space,a", Safe;
        "pick", "Pick commit", "Включить коммит", "p", Safe;
        "reword", "Reword commit", "Изменить сообщение коммита", "r", Safe;
        "squash", "Squash commits", "Объединить коммиты", "s", Safe;
        "fixup", "Fold into previous commit", "Присоединить к предыдущему коммиту", "f", Safe;
        "edit", "Edit commit", "Изменить коммит", "e", Safe;
        "drop", "Drop from rebase", "Исключить из перебазирования", "d", Dangerous;
        "message", "Edit message", "Изменить сообщение", "m", Safe;
        "apply", "Apply rebase", "Применить перебазирование", "Ctrl+S", Dangerous;
        "cancel", "Cancel rebase", "Отменить перебазирование", "Esc", Safe;
    }
    rows! {b,SCOPE_BRANCHES_SNAPSHOT,"vibe.branches.snapshot";
        "up", "Move up", "Вверх", "Up", Safe;
        "down", "Move down", "Вниз", "Down", Safe;
        "page.up", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "page.down", "Next page", "Следующая страница", "PageDown", Safe;
        "first", "First row", "Первая строка", "Home", Safe;
        "last", "Last row", "Последняя строка", "End", Safe;
        "open", "Open snapshot entry", "Открыть запись снимка", "Enter,Right", Safe;
        "parent", "Parent directory", "Родительский каталог", "Backspace,Left", Safe;
        "pane", "Switch pane", "Сменить панель", "Tab", Safe;
        "close", "Close snapshot", "Закрыть снимок", "Esc", Safe;
    }
}
