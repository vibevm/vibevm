#![deny(unsafe_code)]
//! Workspace navigation catalogue. Text input never passes through the command matcher.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{PathBuf, UiLang};
use crate::commands::tree::tui::settings::keyboard_layout::EffectiveLayoutMap;
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Screen {
    Agents,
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
    Agents,
    Projects,
    Worktrees,
    Packages,
    Settings,
}
impl ScreenBlock {
    pub(crate) fn tab_number(self) -> u8 {
        match self {
            Self::Agents => 1,
            Self::Projects => 4,
            Self::Worktrees => 2,
            Self::Packages => 3,
            Self::Settings => 5,
        }
    }
}
impl Screen {
    pub const ORDER: [Self; 13] = [
        Self::Agents,
        Self::Files,
        Self::Commit,
        Self::Log,
        Self::Worktrees,
        Self::Branches,
        Self::Tree,
        Self::Repos,
        Self::Network,
        Self::Projects,
        Self::Bookmarks,
        Self::Contribute,
        Self::Settings,
    ];
    pub fn block(self) -> ScreenBlock {
        match self {
            Self::Agents => ScreenBlock::Agents,
            Self::Projects | Self::Bookmarks | Self::Contribute => ScreenBlock::Projects,
            Self::Files | Self::Commit | Self::Log | Self::Worktrees | Self::Branches => {
                ScreenBlock::Worktrees
            }
            Self::Tree | Self::Repos | Self::Network => ScreenBlock::Packages,
            Self::Settings => ScreenBlock::Settings,
        }
    }
    pub fn is_stub(self) -> bool {
        matches!(self, Self::Agents | Self::Projects | Self::Bookmarks)
    }
    pub fn is_slot_screen(self) -> bool {
        matches!(
            self,
            Self::Files | Self::Commit | Self::Log | Self::Worktrees | Self::Branches
        )
    }
    pub fn digit(self) -> char {
        match self {
            Self::Projects | Self::Bookmarks | Self::Contribute => '9',
            Self::Agents => '1',
            Self::Files => '2',
            Self::Commit => '3',
            Self::Log => '4',
            Self::Worktrees | Self::Branches => '5',
            Self::Tree => '6',
            Self::Repos => '7',
            Self::Network => '8',
            Self::Settings => '0',
        }
    }
    pub fn subtabs(self) -> &'static [Self] {
        match self {
            Self::Worktrees | Self::Branches => &[Self::Worktrees, Self::Branches],
            Self::Projects | Self::Bookmarks | Self::Contribute => {
                &[Self::Projects, Self::Bookmarks, Self::Contribute]
            }
            _ => &[],
        }
    }
    pub fn from_unshifted_digit(c: char, active: Self) -> Option<Self> {
        let tabs = active.subtabs();
        if c == active.digit()
            && let Some(i) = tabs.iter().position(|&s| s == active)
        {
            return Some(tabs[(i + 1) % tabs.len()]);
        }
        Self::ORDER.into_iter().find(|s| s.digit() == c)
    }
    pub fn from_shift_digit(digit: u8, active: Self) -> Option<Self> {
        active
            .subtabs()
            .get(usize::from(digit.checked_sub(1)?))
            .copied()
    }
    pub fn numbered(self, l: UiLang) -> String {
        format!("[{}] {}", self.digit(), self.label(l, false))
    }
    pub fn key_badge(self, layout: &EffectiveLayoutMap) -> String {
        self.subtabs().iter().position(|&s| s == self).map_or_else(
            || self.digit().to_string(),
            |i| layout.badge_for_subtab(i as u8 + 1),
        )
    }
    pub fn stub_description(self, l: UiLang) -> Option<&'static str> {
        Some(match self {
            Self::Agents => l.tr("Agents — not available yet", "Агенты — пока недоступно"),
            Self::Projects => l.tr("Projects — not available yet", "Проекты — пока недоступно"),
            Self::Bookmarks => l.tr(
                "Bookmarks — not available yet",
                "Закладки — пока недоступно",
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
            (Self::Agents, _) => l.tr("Agents", "Агенты"),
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
    FullScreen,
}
#[derive(Debug, Default)]
pub(crate) enum NavIntent {
    #[default]
    Plain,
    SingleFiles(PathBuf),
    OpenCommit(PathBuf),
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
