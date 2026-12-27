#![deny(unsafe_code)]
use super::*;
use vibe_settings::vibemux::keys;

pub(crate) struct Descriptor {
    pub id: Setting,
    pub key: &'static str,
    pub tmux_option: Option<&'static str>,
    pub scope: &'static str,
    pub quick: bool,
    pub command: usize,
    pub category: usize,
    pub row: usize,
    label: (&'static str, &'static str),
    help: (&'static str, &'static str),
}
impl Descriptor {
    pub fn label(&self, l: UiLang) -> &'static str {
        l.tr(self.label.0, self.label.1)
    }
    pub fn explanation(&self, l: UiLang) -> &'static str {
        l.tr(self.help.0, self.help.1)
    }
}
impl Setting {
    pub(crate) fn inline_toggle(self) -> bool {
        matches!(self, Motion | Mouse | Slim | Broadcast)
    }
    pub(crate) fn inspector_link(self) -> bool {
        matches!(self, Restore | LaunchShow | AllowList | TrustedRepos)
    }
    pub(crate) fn descriptor(self) -> &'static Descriptor {
        SETTINGS.iter().find(|r| r.id == self).unwrap()
    }
}
// Declaration order is also the legacy cross-category keyboard order.
pub(crate) const SETTINGS: &[Descriptor] = &[
    Descriptor {
        id: Leader,
        key: keys::LEADER,
        tmux_option: Some("prefix"),
        scope: "user",
        quick: true,
        command: 2,
        category: 1,
        row: 0,
        label: ("Leader key", "Клавиша входа"),
        help: (
            "Press this key before a command.",
            "Нажмите эту клавишу перед командой.",
        ),
    },
    Descriptor {
        id: Ribbon,
        key: keys::RIBBON_MODE,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 0,
        category: 0,
        row: 1,
        label: ("Ribbon", "Лента"),
        help: (
            "Choose when to show the command ribbon.",
            "Выберите, когда показывать ленту команд.",
        ),
    },
    Descriptor {
        id: Dock,
        key: keys::DOCK_VISIBILITY,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 1,
        category: 0,
        row: 2,
        label: ("Dock", "Dock"),
        help: (
            "Choose when to show the Dock.",
            "Выберите, когда показывать Dock.",
        ),
    },
    Descriptor {
        id: Motion,
        key: keys::REDUCED_MOTION,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 3,
        category: 0,
        row: 3,
        label: ("Reduce motion", "Меньше движения"),
        help: (
            "Skip animations when switching views.",
            "Отключите анимацию при смене вида.",
        ),
    },
    Descriptor {
        id: Theme,
        key: keys::THEME,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 4,
        category: 0,
        row: 0,
        label: ("Theme", "Тема"),
        help: (
            "Choose the desktop color scheme.",
            "Выберите цветовую схему рабочего стола.",
        ),
    },
    Descriptor {
        id: Mouse,
        key: keys::MOUSE,
        tmux_option: Some("mouse"),
        scope: "user",
        quick: true,
        command: 6,
        category: 1,
        row: 4,
        label: ("Mouse", "Мышь"),
        help: (
            "Use the mouse to select and move windows.",
            "Выбирайте и перемещайте окна мышью.",
        ),
    },
    Descriptor {
        id: Slim,
        key: keys::SLIM,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 7,
        category: 0,
        row: 5,
        label: ("Slim bar", "Тонкая строка"),
        help: (
            "Use a compact status bar.",
            "Используйте компактную строку состояния.",
        ),
    },
    Descriptor {
        id: Broadcast,
        key: keys::BROADCAST,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 8,
        category: 0,
        row: 6,
        label: ("Broadcast", "Ввод во все окна"),
        help: (
            "Send keyboard input to all windows.",
            "Отправляйте ввод с клавиатуры во все окна.",
        ),
    },
    Descriptor {
        id: Grids,
        key: keys::GRIDS,
        tmux_option: None,
        scope: "user",
        quick: true,
        command: 9,
        category: 2,
        row: 0,
        label: ("Desktop grids", "Сетки столов"),
        help: (
            "Edit the desktop window layout.",
            "Измените расположение окон на столе.",
        ),
    },
    Descriptor {
        id: Restore,
        key: keys::RESTORE_PROGRAM,
        tmux_option: None,
        scope: "machine",
        quick: false,
        command: 10,
        category: 11,
        row: 0,
        label: ("restore.program", "restore.program"),
        help: (
            "Choose the program to run when restoring a session.",
            "Выберите программу для восстановления сеанса.",
        ),
    },
    Descriptor {
        id: BaseIndex,
        key: "base-index",
        tmux_option: Some("base-index"),
        scope: "-g",
        quick: false,
        command: 11,
        category: 3,
        row: 0,
        label: ("First window index", "Первый номер окна"),
        help: (
            "Set the starting number for windows.",
            "Укажите начальный номер окна.",
        ),
    },
    Descriptor {
        id: Border,
        key: "pane-border-status",
        tmux_option: Some("pane-border-status"),
        scope: "-w",
        quick: false,
        command: 12,
        category: 3,
        row: 1,
        label: ("Window border status", "Статус на границе окна"),
        help: (
            "Show titles above or below panes, or turn them off.",
            "Показывайте заголовки сверху, снизу или отключите их.",
        ),
    },
    Descriptor {
        id: Passthrough,
        key: "allow-passthrough",
        tmux_option: Some("allow-passthrough"),
        scope: "-p",
        quick: false,
        command: 13,
        category: 6,
        row: 0,
        label: ("Allow passthrough", "Сквозная передача"),
        help: (
            "Allow terminal sequences from applications.",
            "Разрешите передачу управляющих последовательностей терминалу.",
        ),
    },
    Descriptor {
        id: History,
        key: "history-limit",
        tmux_option: Some("history-limit"),
        scope: "-g",
        quick: false,
        command: 14,
        category: 6,
        row: 1,
        label: ("Scrollback limit", "Размер истории"),
        help: (
            "Set the number of lines kept in history.",
            "Укажите число строк в истории.",
        ),
    },
    Descriptor {
        id: WindowSize,
        key: "window-size",
        tmux_option: Some("window-size"),
        scope: "-w",
        quick: false,
        command: 15,
        category: 7,
        row: 0,
        label: ("Window size", "Размер окна"),
        help: (
            "Manual locks the desktop at its current size.",
            "Режим manual фиксирует текущий размер стола.",
        ),
    },
    Descriptor {
        id: ConfigFile,
        key: "vibemux.conf",
        tmux_option: Some("prefix"),
        scope: "-g",
        quick: false,
        command: 16,
        category: 9,
        row: 0,
        label: ("Config file", "Файл настроек"),
        help: ("Source of the prefix key.", "Источник клавиши входа."),
    },
    Descriptor {
        id: DefaultGrid,
        key: "default-grid",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 17,
        category: 2,
        row: 1,
        label: ("Default grid", "Сетка по умолчанию"),
        help: (
            "Choose a layout for new grid desktops in this client.",
            "Выберите сетку для новых столов в этом клиенте.",
        ),
    },
    Descriptor {
        id: DesktopMode,
        key: "desktop-mode",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 18,
        category: 3,
        row: 2,
        label: ("Default desktop mode", "Режим стола по умолчанию"),
        help: (
            "Start new desktops in tiling, grid or floating mode.",
            "Создавайте столы в плиточном режиме , сеточном или плавающем режиме.",
        ),
    },
    Descriptor {
        id: ConfirmClose,
        key: "confirm-close",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 19,
        category: 3,
        row: 3,
        label: ("Confirm close", "Подтверждать закрытие"),
        help: (
            "Confirm with Enter or cancel with Esc.",
            "Enter — закрыть, Esc — отменить.",
        ),
    },
    Descriptor {
        id: FollowMouse,
        key: "focus-follows-mouse",
        tmux_option: Some("focus-follows-mouse"),
        scope: "-g",
        quick: false,
        command: 20,
        category: 5,
        row: 5,
        label: ("Focus follows mouse", "Фокус следует за мышью"),
        help: (
            "Focus the pane under the pointer.",
            "Переводите фокус на панель под указателем.",
        ),
    },
    Descriptor {
        id: SelectionModifier,
        key: "selection-modifier",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 21,
        category: 5,
        row: 6,
        label: (
            "Plain text selection modifier",
            "Модификатор выделения текста",
        ),
        help: (
            "Hold the modifier to select text in the terminal.",
            "Удерживайте модификатор для выделения текста в терминале.",
        ),
    },
    Descriptor {
        id: HandOver,
        key: "hand-over",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 22,
        category: 7,
        row: 1,
        label: ("2-second hand-over", "Передача через 2 секунды"),
        help: (
            "Wait two seconds before taking size ownership, or take it instantly.",
            "Передавайте управление размером через две секунды или сразу.",
        ),
    },
    Descriptor {
        id: ResizeHud,
        key: "resize-hud",
        tmux_option: None,
        scope: "client",
        quick: false,
        command: 23,
        category: 7,
        row: 2,
        label: ("Resize HUD", "Индикатор размера"),
        help: (
            "Show dimensions while resizing this client.",
            "Показывайте размеры при изменении окна клиента.",
        ),
    },
    Descriptor {
        id: LaunchShow,
        key: keys::AGENTS_LAUNCH_SHOW,
        tmux_option: None,
        scope: "machine",
        quick: false,
        command: 24,
        category: 11,
        row: 7,
        label: ("Launcher visibility", "Видимость приложений"),
        help: (
            "Open in All tmux options.",
            "Открыть во всех параметрах tmux.",
        ),
    },
    Descriptor {
        id: DirectKeys,
        key: keys::DIRECT_KEYS,
        tmux_option: None,
        scope: "user",
        quick: false,
        command: 25,
        category: 1,
        row: 4,
        label: ("Direct keys", "Прямые клавиши"),
        help: (
            "Open in All tmux options.",
            "Открыть во всех параметрах tmux.",
        ),
    },
    Descriptor {
        id: AllowList,
        key: keys::RESTORE_ALLOW_LIST,
        tmux_option: None,
        scope: "machine",
        quick: false,
        command: 27,
        category: 11,
        row: 10,
        label: ("Restore allow list", "Разрешённые команды"),
        help: (
            "Open in All tmux options.",
            "Открыть во всех параметрах tmux.",
        ),
    },
    Descriptor {
        id: TrustedRepos,
        key: keys::TRUSTED_REPOS,
        tmux_option: None,
        scope: "machine",
        quick: false,
        command: 28,
        category: 2,
        row: 11,
        label: ("Trusted repositories", "Доверенные репозитории"),
        help: (
            "Open in All tmux options.",
            "Открыть во всех параметрах tmux.",
        ),
    },
    Descriptor {
        id: Clipboard,
        key: "set-clipboard",
        tmux_option: Some("set-clipboard"),
        scope: "-s",
        quick: false,
        command: 29,
        category: 4,
        row: 0,
        label: ("OSC 52 clipboard policy", "Политика буфера OSC 52"),
        help: (
            "on: allow apps and copies · external: copies only · off: disable OSC 52",
            "on: приложения и копирование · external: только копирование · off: отключить OSC 52",
        ),
    },
    Descriptor {
        id: All,
        key: "vibemux.options",
        tmux_option: None,
        scope: "navigation",
        quick: true,
        command: 5,
        category: 12,
        row: 0,
        label: ("All tmux options", "Все параметры tmux"),
        help: (
            "Inspect and edit all tmux options.",
            "Просмотрите и измените параметры tmux.",
        ),
    },
];

#[test]
fn every_schema_key_has_one_settings_entry() {
    let schema = vibe_settings::vibemux::descriptors();
    for key in schema.keys() {
        let mut entries = SETTINGS.iter().filter(|d| d.key == key);
        if key == keys::TMUX_SHIM {
            assert!(entries.next().is_none());
            continue;
        }
        let item = entries.next().unwrap_or_else(|| panic!("missing {key}"));
        assert!(entries.next().is_none(), "{key}");
        let machine = schema.get(key).unwrap().scope == vibe_settings::schema::Scope::Machine;
        assert_eq!(
            item.scope,
            if machine { "machine" } else { "user" },
            "{key}"
        );
    }
}
