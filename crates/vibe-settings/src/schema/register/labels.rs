#![deny(unsafe_code)]
pub(super) fn label(id: &str) -> (String, String) {
    let pair = match id {
        "SET-AGENTS-KEEP-COMPUTER-AWAKE" => ("Prevent sleep", "Не давать компьютеру уснуть"),
        "SET-AGENTS-KEEP-SCREEN-ON" => ("Keep display on", "Не гасить экран"),
        "SET-TERMINAL-FOCUS-FOLLOWS-MOUSE" => ("Focus follows mouse", "Фокус следует за мышью"),
        "SET-TERMINAL-BOLD-BRIGHT-COLORS" => ("Bold as bright", "Яркие цвета для жирного текста"),
        "SET-TERMINAL-INACTIVE-PANE-OPACITY" => {
            ("Dim inactive panes", "Затемнять неактивные панели")
        }
        "SET-INPUT-MIDDLE-CLICK-PASTE" => ("Middle-click paste", "Вставка средней кнопкой мыши"),
        "SET-TERMINAL-RIGHT-CLICK-TO-PASTE" => ("Right-click paste", "Вставка правой кнопкой мыши"),
        "SET-APPEARANCE-LANGUAGE" => ("Language", "Язык"),
        "SET-APPEARANCE-THEME" => ("Theme", "Тема"),
        "SET-TERMINAL-WORD-SEPARATORS" => ("Word separators", "Разделители слов"),
        "SET-TERMINAL-MAX-RUNNING-TERMINALS" => ("Terminal limit", "Лимит терминалов"),
        "SET-TERMINAL-SCROLLBACK-ROWS" => ("Scrollback rows", "Строки истории терминала"),
        "SET-TERMINAL-CURSOR-SHAPE" => ("Cursor shape", "Форма курсора"),
        "SET-TERMINAL-CURSOR-BLINK" => ("Blink cursor", "Мигание курсора"),
        "SET-TERMINAL-COPY-ON-SELECT" => ("Copy on select", "Копировать при выделении"),
        "SET-SSH-CONNECTION-REUSE" => (
            "Reuse SSH connections",
            "Повторное использование подключений SSH",
        ),
        "SET-SSH-RECONNECT-ON-LAUNCH" => ("Reconnect on launch", "Подключаться при запуске"),
        "SET-WORKSPACES-CARD-PROPERTIES" => ("Card properties", "Свойства карточки"),
        "SET-WORKSPACES-DEFAULT-HOST" => ("Default host", "Хост по умолчанию"),
        "NATIVE-TERMINAL-BELL" => ("Bell", "Звонок"),
        "NATIVE-TERMINAL-WRAP" => ("Wrap lines", "Перенос строк"),
        "NATIVE-ATTENTION-HOURS" => ("Quiet hours", "Тихие часы"),
        "KEY-GLOBAL-OPEN-SETTINGS" => ("Open settings", "Открыть настройки"),
        "KEY-GLOBAL-SETTINGS-SEARCH" => ("Search settings", "Поиск в настройках"),
        _ => {
            let (_, rest) = id.split_once('-').unwrap();
            let (domain, name) = rest.split_once('-').unwrap_or((rest, rest));
            let section = match domain {
                "TERMINAL" => "Терминал",
                "EDITOR" => "Редактор",
                "AGENTS" => "Агенты",
                "APPEARANCE" => "Оформление",
                "ACCOUNTS" => "Учётные записи",
                "REPO" => "Репозиторий",
                "AUTOMATIONS" => "Автоматизация",
                "CHAT" => "Чат",
                "BROWSER" => "Браузер",
                "BOTS" => "Боты",
                "WORKSPACES" => "Рабочие деревья",
                "GENERAL" => "Общие",
                "CLEANUP" => "Очистка",
                "NOTIFICATIONS" | "ATTENTION" => "Уведомления",
                "PHONE" => "Телефон",
                "ORCHESTRATION" => "Оркестрация",
                "LINK" => "Ссылки",
                "REMOTE" => "Удалённый доступ",
                "TASKS" => "Задачи",
                "SESSION" => "Сеансы",
                "PRIVACY" => "Конфиденциальность",
                "EXPERIMENTAL" => "Эксперименты",
                "ADVANCED" => "Дополнительно",
                "INTEGRATIONS" => "Интеграции",
                "MOBILE" => "Мобильные устройства",
                _ => "Настройка",
            };
            let en = rest.to_lowercase().replace('-', " ");
            return (
                en,
                if id.starts_with("KEY-") {
                    format!("Сочетание клавиш: {rest}")
                } else {
                    format!(
                        "{section}: {}",
                        if section == "Настройка" {
                            rest
                        } else {
                            name
                        }
                    )
                },
            );
        }
    };
    (pair.0.into(), pair.1.into())
}
