#![deny(unsafe_code)]
use super::*;
pub(super) fn register(b: &mut WorkspaceActionBundle) {
    rows! {b,SCOPE_REPOS,"vibe.repos";
        "pane", "Switch pane", "Сменить панель", "Tab,Left,Right", Safe;
        "up", "Previous row", "Предыдущая строка", "Up,k", Safe;
        "down", "Next row", "Следующая строка", "Down,j", Safe;
        "open", "Open card", "Открыть карточку", "Enter", Safe;
        "files", "Open in Files", "Открыть в файлах", "f", Safe;
        "worktrees", "Open in Worktrees", "Открыть в рабочих деревьях", "w", Safe;
        "tree", "Return to Tree", "Вернуться к дереву", "g", Safe;
        "info", "Repository card", "Карточка репозитория", "i", Safe;
        "menu", "Repository actions", "Действия с репозиторием", "a,F2", Safe;
        "filter", "Filter packages", "Фильтр пакетов", "/", Safe;
        "refresh", "Refresh repositories", "Обновить репозитории", "r", Safe;
        "name", "Sort by name", "Сортировать по имени", "Alt+N", Safe;
        "version", "Sort by version", "Сортировать по версии", "Alt+V", Safe;
        "kind", "Sort by kind", "Сортировать по типу", "Alt+K", Safe;
        "copy", "Cherry-pick packages", "Выборочно скопировать пакеты", "F5", Mutating;
        "share", "Share package", "Поделиться пакетом", "s", Safe;
        "quit", "Quit workspace", "Выйти из рабочего пространства", "q", Safe;
    }
    rows! {b,SCOPE_REPOS_PACKAGES,"vibe.repos.packages";
        "import", "Import Spot access", "Импортировать доступ Spot", "i", Mutating;
    }
    rows! {b,SCOPE_REPOS_MENU,"vibe.repos.menu";
        "createspot", "Create Spot repository", "Создать Spot-репозиторий", "c", Mutating;
        "add", "Add repository", "Добавить репозиторий", "+", Mutating;
        "infoandlink", "Repository info and link", "Сведения и ссылка подключения", "l", Safe;
        "editsettings", "Edit Spot settings", "Настройки Spot-репозитория", "e", Mutating;
        "toggle", "Enable / disable locally", "Включить / отключить локально", "Space", Mutating;
        "recover", "Recover Spot index", "Восстановить индекс META", "R", Mutating;
        "gc", "Inspect orphaned posts", "Проверить лишние посты", "g", Safe;
        "export", "Export Spot access", "Экспортировать доступ", "x", Mutating;
        "sync", "Sync Git registries", "Синхронизировать Git-реестры", "S", Mutating;
        "forget", "Forget repository", "Удалить из конфигурации", "d", Dangerous;
        "deleteremote", "Delete remote channel", "Удалить канал в Telegram", "D", Dangerous;
        "install", "Install package", "Установить пакет", "I", Mutating;
        "publish", "Publish package", "Опубликовать пакет", "p", Mutating;
        "share", "Share archive", "Отправить архив", "s", Safe;
        "editcaption", "Edit post caption", "Изменить подпись поста", "E", Mutating;
        "updatemeta", "Update META", "Обновить META", "u", Mutating;
        "removeversion", "Remove version", "Удалить версию", "Delete", Dangerous;
        "deletemessages", "Delete package messages", "Удалить сообщения пакета", "X", Dangerous;
    }
    rows! {b,SCOPE_NETWORK,"vibe.network";
        "clear.filter", "Clear filter", "Очистить фильтр", "Esc", Safe;
        "up", "Previous connection", "Предыдущее подключение", "Up,k", Safe;
        "down", "Next connection", "Следующее подключение", "Down,j", Safe;
        "first", "First connection", "Первое подключение", "Home", Safe;
        "last", "Last connection", "Последнее подключение", "End", Safe;
        "pane", "Switch pane", "Сменить панель", "Tab,BackTab", Safe;
        "collapse", "Collapse provider", "Свернуть провайдера", "Left", Safe;
        "expand", "Expand provider", "Развернуть провайдера", "Right", Safe;
        "fold", "Toggle provider", "Переключить провайдера", "Space", Safe;
        "open", "Open in Repositories", "Открыть в репозиториях", "Enter", Safe;
        "filter", "Filter connections", "Фильтр подключений", "/", Safe;
        "reload", "Reload network", "Обновить сеть", "r,R", Safe;
        "menu", "Network actions", "Сетевые действия", "a,F2", Safe;
        "login", "Sign in to Telegram", "Войти в Telegram", "l", Mutating;
        "check", "Check all Telegram accounts", "Проверить все аккаунты Telegram", "S", Safe;
        "start", "Start Telegram service", "Запустить службу Telegram", "D,m", Mutating;
        "stop", "Stop Telegram service", "Остановить службу Telegram", "K", Mutating;
        "stop.all", "Stop all Telegram services", "Остановить все службы Telegram", "X", Dangerous;
        "pin", "Telegram PIN settings", "Настройки ПИН-кода Telegram", "P", Safe;
        "social", "Telegram social settings", "Социальные настройки Telegram", "u", Safe;
        "clear", "Clear cache", "Очистить кэш", "F8", Dangerous;
        "rebind", "Rebind unbound repositories", "Перепривязать свободные репозитории", "f", Mutating;
        "quit", "Quit workspace", "Выйти из рабочего пространства", "q", Safe;
    }
    rows! {b,SCOPE_NETWORK_ACCOUNT,"vibe.network.account";
        "default", "Set default account", "Выбрать основной аккаунт", "d", Mutating;
        "status", "Account status", "Состояние аккаунта", "s", Safe;
        "rename", "Rename account", "Переименовать аккаунт", "n", Mutating;
        "create", "Create repository", "Создать репозиторий", "c", Mutating;
        "remove", "Remove account", "Удалить аккаунт", "x", Dangerous;
        "revoke", "Revoke session", "Отозвать сеанс", "X", Dangerous;
    }
    rows! {b,SCOPE_NETWORK_SPOT,"vibe.network.spot";
        "share", "Share repository", "Поделиться репозиторием", "s", Safe;
        "bind", "Rebind repository", "Перепривязать репозиторий", "b", Mutating;
        "toggle", "Enable or disable repository", "Включить или отключить репозиторий", "t", Mutating;
        "info", "Repository information", "Сведения о репозитории", "i", Safe;
    }
    rows! {b,SCOPE_NETWORK_TORRENT,"vibe.network.torrent";
        "dht", "Toggle DHT", "Переключить DHT", "d", Mutating;
        "utp", "Toggle uTP", "Переключить uTP", "u", Mutating;
        "upnp", "Toggle UPnP", "Переключить UPnP", "U", Mutating;
        "tracker", "Toggle tracker", "Переключить трекер", "t", Mutating;
    }
    rows! {b,SCOPE_NETWORK_ITEM,"vibe.network.item";
        "pause", "Pause or resume torrent", "Приостановить или продолжить раздачу", "p", Mutating;
        "magnet", "Share magnet link", "Поделиться магнитной ссылкой", "s", Safe;
        "remove", "Remove torrent", "Удалить раздачу", "x", Dangerous;
    }
    rows! {b,SCOPE_CONTRIB,"vibe.contrib";
        "pane", "Switch pane", "Сменить панель", "Tab,BackTab,Left,Right", Safe;
        "up", "Previous row", "Предыдущая строка", "Up,k", Safe;
        "down", "Next row", "Следующая строка", "Down,j", Safe;
        "first", "First row", "Первая строка", "Home", Safe;
        "last", "Last row", "Последняя строка", "End", Safe;
        "prev", "Previous page", "Предыдущая страница", "PageUp", Safe;
        "next", "Next page", "Следующая страница", "PageDown", Safe;
        "fold", "Toggle accordion", "Свернуть или развернуть раздел", "z", Safe;
        "tree", "Open in Tree", "Открыть в дереве", "Enter,t", Safe;
        "files", "Open in Files", "Открыть в файлах", "f", Safe;
        "worktrees", "Open in Worktrees", "Открыть в рабочих деревьях", "w", Safe;
        "mark", "Stage package", "Отметить пакет", "Space", Safe;
        "all", "Stage all", "Отметить всё", "a", Safe;
        "clear", "Unstage all", "Снять все отметки", "u", Safe;
        "add", "Add package", "Добавить пакет", "+,A", Mutating;
        "new", "Create area", "Создать область", "n", Mutating;
        "rename", "Rename area", "Переименовать область", "r", Mutating;
        "remove", "Remove area", "Удалить область", "x", Dangerous;
        "default", "Set default area", "Выбрать основную область", "d", Mutating;
        "members", "Edit area members", "Изменить состав области", "m", Mutating;
        "delete", "Remove package", "Удалить пакет", "X", Dangerous;
        "edit", "Edit publication settings", "Изменить настройки публикации", "e", Mutating;
        "deploy", "Deploy packages", "Опубликовать пакеты", "P", Dangerous;
        "filter", "Filter packages", "Фильтр пакетов", "/", Safe;
        "quit", "Quit workspace", "Выйти из рабочего пространства", "q", Safe;
    }
}
