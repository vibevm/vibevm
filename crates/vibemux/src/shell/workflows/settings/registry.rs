#![deny(unsafe_code)]
use super::*;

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
    pub(crate) fn descriptor(self) -> &'static Descriptor {
        SETTINGS.iter().find(|r| r.id == self).unwrap()
    }
}
// Declaration order is also the legacy cross-category keyboard order.
pub(crate) const SETTINGS: &[Descriptor] = &[
    Descriptor {
        id: Leader,
        key: "vibemux.leader",
        tmux_option: Some("prefix"),
        scope: "-g",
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
        key: "vibemux.ribbon_mode",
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
        key: "vibemux.dock_visibility",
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
        key: "vibemux.reduced_motion",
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
        key: "vibemux.theme",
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
        key: "vibemux.mouse",
        tmux_option: Some("mouse"),
        scope: "-g",
        quick: true,
        command: 6,
        category: 0,
        row: 4,
        label: ("Mouse", "Мышь"),
        help: (
            "Use the mouse to select and move windows.",
            "Выбирайте и перемещайте окна мышью.",
        ),
    },
    Descriptor {
        id: Slim,
        key: "vibemux.slim",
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
        key: "vibemux.broadcast",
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
        key: "vibemux.grids",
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
        key: "vibemux.restore.program",
        tmux_option: None,
        scope: "user",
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
