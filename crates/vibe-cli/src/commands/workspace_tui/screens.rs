//! Workspace navigation catalogue. Text input never passes through the command matcher.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{PathBuf, UiLang};
use crate::commands::tree::tui::{settings::keyboard_layout::EffectiveLayoutMap, theme::Role};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers as M};
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Screen {
    Tree,
    Worktrees,
    Files,
    Repos,
    Network,
    #[serde(rename = "contributions", alias = "contribute")]
    Contribute,
    Settings,
    Projects,
    Bookmarks,
    Commit,
    Log,
    Branches,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenBlock {
    Projects,
    Worktrees,
    Packages,
    Settings,
}
impl ScreenBlock {
    pub(crate) fn role(self) -> Role {
        match self {
            Self::Projects => Role::Gold,
            Self::Worktrees => Role::Foam,
            Self::Packages => Role::Accent,
            Self::Settings => Role::Rose,
        }
    }
}
impl Screen {
    pub const ORDER: [Self; 12] = [
        Self::Projects,
        Self::Bookmarks,
        Self::Contribute,
        Self::Files,
        Self::Commit,
        Self::Log,
        Self::Worktrees,
        Self::Branches,
        Self::Tree,
        Self::Repos,
        Self::Network,
        Self::Settings,
    ];
    pub fn block(self) -> ScreenBlock {
        match self {
            Self::Projects | Self::Bookmarks | Self::Contribute => ScreenBlock::Projects,
            Self::Files | Self::Commit | Self::Log | Self::Worktrees | Self::Branches => {
                ScreenBlock::Worktrees
            }
            Self::Tree | Self::Repos | Self::Network => ScreenBlock::Packages,
            Self::Settings => ScreenBlock::Settings,
        }
    }
    pub fn is_stub(self) -> bool {
        matches!(
            self,
            Self::Projects | Self::Bookmarks | Self::Commit | Self::Log | Self::Branches
        )
    }
    pub fn is_slot_screen(self) -> bool {
        matches!(self, Self::Files | Self::Worktrees | Self::Branches)
    }
    pub fn digit(self) -> char {
        match self {
            Self::Projects | Self::Bookmarks | Self::Contribute => '1',
            Self::Files => '2',
            Self::Commit => '3',
            Self::Log => '4',
            Self::Worktrees => '5',
            Self::Branches => '6',
            Self::Tree => '7',
            Self::Repos => '8',
            Self::Network => '9',
            Self::Settings => '0',
        }
    }
    pub fn from_unshifted_digit(c: char, active: Self) -> Option<Self> {
        if c == '1' {
            return Some(match active {
                Self::Contribute => Self::Projects,
                Self::Projects => Self::Bookmarks,
                _ => Self::Contribute,
            });
        }
        Self::ORDER.iter().copied().find(|s| s.digit() == c)
    }
    pub fn from_shift_digit(digit: u8) -> Option<Self> {
        match digit {
            1 => Some(Self::Projects),
            2 => Some(Self::Bookmarks),
            3 => Some(Self::Contribute),
            _ => None,
        }
    }
    pub fn key_badge(self, layout: &EffectiveLayoutMap) -> String {
        match self {
            Self::Projects => layout.badge_for_projects_tab(1),
            Self::Bookmarks => layout.badge_for_projects_tab(2),
            Self::Contribute => layout.badge_for_projects_tab(3),
            _ => self.digit().to_string(),
        }
    }
    pub fn stub_description(self, l: UiLang) -> Option<&'static str> {
        Some(match self {
            Self::Projects => l.tr(
                "Projects · planned: vwt-projects-2026-12",
                "Проекты · запланировано: vwt-projects-2026-12",
            ),
            Self::Bookmarks => l.tr(
                "Bookmarks · planned: vwt-editor-bookmarks-2026-12",
                "Закладки · запланировано: vwt-editor-bookmarks-2026-12",
            ),
            Self::Commit => l.tr(
                "Commit · planned: vwt-git-client-2026-12",
                "Коммит · запланировано: vwt-git-client-2026-12",
            ),
            Self::Log => l.tr(
                "Log · planned: vwt-git-client-2026-12",
                "Журнал · запланировано: vwt-git-client-2026-12",
            ),
            Self::Branches => l.tr(
                "Branches · planned: Wave 3",
                "Ветки · запланировано: Волна 3",
            ),
            _ => return None,
        })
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
            (Self::Contribute, false) => l.tr("Contributions", "Вклад"),
            (Self::Projects, _) => l.tr("Projects", "Проекты"),
            (Self::Bookmarks, _) => l.tr("Bookmarks", "Закладки"),
            (Self::Commit, _) => l.tr("Commit", "Коммит"),
            (Self::Log, _) => l.tr("Log", "Журнал"),
            (Self::Branches, _) => l.tr("Branches", "Ветки"),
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
