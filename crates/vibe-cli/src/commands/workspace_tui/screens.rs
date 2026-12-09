//! Workspace navigation catalogue. Text input never passes through the command matcher.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{PathBuf, UiLang};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers as M};
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Screen {
    Tree,
    Worktrees,
    Files,
    Repos,
    Network,
    Contribute,
    Settings,
}
impl Screen {
    pub const ORDER: [Self; 7] = [
        Self::Tree,
        Self::Worktrees,
        Self::Files,
        Self::Repos,
        Self::Network,
        Self::Contribute,
        Self::Settings,
    ];
    pub fn digit(self) -> char {
        (b'1'
            + Self::ORDER
                .iter()
                .position(|v| *v == self)
                .unwrap_or_default() as u8) as char
    }
    pub fn from_digit(c: char) -> Option<Self> {
        Self::ORDER.iter().copied().find(|s| s.digit() == c)
    }
    pub fn available(self, project: bool) -> bool {
        self != Self::Tree || project
    }
    pub fn next(self, project: bool) -> Self {
        let i = Self::ORDER
            .iter()
            .position(|s| *s == self)
            .unwrap_or_default();
        Self::ORDER
            .iter()
            .cycle()
            .skip(i + 1)
            .copied()
            .find(|s| s.available(project))
            .unwrap_or(self)
    }
    pub fn label(self, l: UiLang, short: bool) -> &'static str {
        match (self, short) {
            (Self::Tree, true) => l.tr("Tree", "Дерево"),
            (Self::Tree, false) => l.tr("Project Tree", "Дерево проекта"),
            (Self::Worktrees, _) => l.tr("Worktrees", "Рабочие деревья"),
            (Self::Files, _) => l.tr("Files", "Файлы"),
            (Self::Repos, true) => l.tr("Repos", "Репо"),
            (Self::Repos, false) => l.tr("Repositories", "Репозитории"),
            (Self::Network, true) => l.tr("Net", "Сеть"),
            (Self::Network, false) => l.tr("Network", "Сеть"),
            (Self::Contribute, true) => l.tr("Contrib", "Вклад"),
            (Self::Contribute, false) => l.tr("Contribute", "Контрибьютор"),
            (Self::Settings, true) => l.tr("Prefs", "Настр."),
            (Self::Settings, false) => l.tr("Settings", "Настройки"),
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ShellMode {
    #[default]
    Full,
    Zen,
}
#[derive(Debug, Default)]
pub(crate) enum NavIntent {
    #[default]
    Plain,
    SingleFiles(PathBuf),
    OpenFiles {
        left: PathBuf,
        right: Option<PathBuf>,
    },
    #[allow(
        dead_code,
        reason = "Entry intent for path-aware launchers and the Files receiver"
    )]
    FocusWorktree {
        common_dir: PathBuf,
        path: PathBuf,
    },
    OpenProject(PathBuf),
    Select(super::search_everywhere::Target),
}
pub(crate) struct LaunchEntry {
    pub screen: Screen,
    pub mode: ShellMode,
    pub root: PathBuf,
    pub selected: Option<String>,
    pub offline: bool,
    pub intent: NavIntent,
}
pub(crate) fn normalize_command_char(c: char) -> char {
    let ru = "яцщфаолзьтсрм";
    let en = b"zwoafjkpmnchv";
    let lower = c.to_lowercase().next().unwrap_or(c);
    ru.chars().position(|r| r == lower).map_or(c, |i| {
        if c.is_uppercase() {
            (en[i] as char).to_ascii_uppercase()
        } else {
            en[i] as char
        }
    })
}
pub(super) fn toggle_chord(k: KeyEvent) -> bool {
    if k.kind != KeyEventKind::Press {
        return false;
    }
    if k.code == KeyCode::F(11) {
        return k.modifiers.is_empty();
    }
    let KeyCode::Char(c) = k.code else {
        return false;
    };
    let c = normalize_command_char(c);
    matches!(c, 'z' | 'Z')
        && (k.modifiers == (M::CONTROL | M::SHIFT)
            || k.modifiers == M::ALT
            || c == 'Z' && (k.modifiers == M::CONTROL || k.modifiers == (M::ALT | M::SHIFT)))
}
