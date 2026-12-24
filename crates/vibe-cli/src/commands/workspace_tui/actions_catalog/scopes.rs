#![deny(unsafe_code)]
use super::{ActionScope, Catalogue, MessageKey, Msg, Screen};
use std::sync::LazyLock;

macro_rules! scopes {
    ($($name:ident, $kind:ident, $id:literal, $en:literal, $ru:literal;)*) => {
        $(pub static $name: LazyLock<ActionScope> = LazyLock::new(|| ActionScope::$kind($id, Msg::new(MessageKey::new(concat!("scope.",$id)), $en)));)*
        pub(super) fn translate(ru: &mut Catalogue){$(ru.insert($name.label.key().clone(),$ru);)*}
    };
}
scopes! {
    SCOPE_EVERYWHERE, global, "everywhere", "Everywhere", "Везде";
    SCOPE_WORKTREE_TABS, global, "everywhere.worktree_tabs", "Worktree tabs", "Вкладки рабочих деревьев";
    SCOPE_PICKER, global, "everywhere.project", "Project screens", "Экраны проектов";
    SCOPE_DIFF, screen, "diff", "Diff viewer", "Просмотр различий";
    SCOPE_FILES, screen, "files", "Files", "Файлы";
    SCOPE_COMMIT, screen, "commit", "Commit", "Коммит";
    SCOPE_LOG, screen, "log", "Git Log", "История Git";
    SCOPE_WORKTREES, screen, "worktrees", "Worktrees", "Рабочие деревья";
    SCOPE_BRANCHES, screen, "branches", "Branches", "Ветки";
    SCOPE_TREE, screen, "tree", "Project Tree", "Дерево проекта";
    SCOPE_REPOS, screen, "repos", "Repositories", "Репозитории";
    SCOPE_NETWORK, screen, "network", "Network", "Сеть";
    SCOPE_CONTRIB, screen, "contributions", "Contributions", "Публикации";
    SCOPE_SETTINGS, screen, "settings", "Settings", "Настройки";
    SCOPE_EDITOR_SHELL, text_input, "editor.shell", "Editor Shell", "Оболочка редактора";
    SCOPE_SOURCE_EDITOR, text_input, "editor.source", "Source Editor", "Редактор кода";
    SCOPE_MARKDOWN_EDITOR, text_input, "editor.markdown", "Markdown Editor", "Редактор Markdown";
    SCOPE_MODALS, screen, "modals", "Dialogs & Modals", "Окна и диалоги";
    SCOPE_PANE_FIND, text_input, "agents.find", "Pane search", "Поиск в панели";
    SCOPE_AGENTS, screen, "agents", "Agents", "Агенты";
    SCOPE_PROJECTS, screen, "projects", "Projects", "Проекты";
    SCOPE_BOOKMARKS, screen, "bookmarks", "Bookmarks", "Закладки";
    SCOPE_LOG_BRANCHES, screen, "log.branches", "Log: branches", "История: ветки";
    SCOPE_COMMIT_TREE_DIFF, screen, "commit.tree_diff", "Commit · Tree/Diff", "Коммит · Дерево/Дифф";
    SCOPE_COMMIT_DIFF, screen, "commit.diff", "Commit: diff", "Коммит: изменения";
    SCOPE_COMMIT_SHELF, screen, "commit.shelf", "Commit: shelf", "Коммит: полка";
    SCOPE_REPOS_PACKAGES, screen, "repos.packages", "Repositories: packages", "Репозитории: пакеты";
    SCOPE_REPOS_MENU, screen, "repos.menu", "Repository menu", "Меню репозитория";
    SCOPE_NETWORK_ACCOUNT, screen, "network.account", "Telegram account", "Учётная запись Telegram";
    SCOPE_NETWORK_SPOT, screen, "network.spot", "Spot repository", "Репозиторий Spot";
    SCOPE_NETWORK_TORRENT, screen, "network.torrent", "Torrent provider", "Провайдер Torrent";
    SCOPE_NETWORK_ITEM, screen, "network.item", "Torrent item", "Раздача";
    SCOPE_SETTINGS_KEYBOARD, screen, "settings.keyboard", "Keyboard", "Клавиатура";
    SCOPE_FILES_VIEWER, screen, "files.viewer", "File viewer", "Просмотр файла";
    SCOPE_FILES_COMPARE, screen, "files.compare", "Directory comparison", "Сравнение каталогов";
    SCOPE_FILES_DIFF, screen, "files.diff", "File comparison", "Сравнение файлов";
    SCOPE_FILES_ARCHIVE, screen, "files.archive", "Archive", "Архив";
    SCOPE_FILES_FIND, screen, "files.find", "Find files", "Поиск файлов";
    SCOPE_FILES_PANELIZE, screen, "files.panelize", "Panelize", "Вывод на панель";
    SCOPE_LOG_REBASE, screen, "log.rebase", "Interactive rebase", "Интерактивное перебазирование";
    SCOPE_LOG_RESET, screen, "log.reset", "Reset branch", "Сброс ветки";
    SCOPE_COMMIT_RESOLVER, screen, "commit.resolver", "Resolve conflicts", "Разрешение конфликтов";
    SCOPE_MODALS_CACHE, screen, "modals.cache", "Local cache", "Локальный кэш";
    SCOPE_MODALS_SEARCH, screen, "modals.search", "Search everywhere", "Поиск везде";
    SCOPE_MODALS_CHANGES, screen, "modals.changes", "Changes", "Изменения";
    SCOPE_MODALS_MERGE, screen, "modals.merge", "Merge", "Слияние";
    SCOPE_MODALS_PUSH, screen, "modals.push", "Push preview", "Просмотр отправки";
    SCOPE_MODALS_SHARE, screen, "modals.share", "Share", "Поделиться";
    SCOPE_MODALS_FIND, screen, "modals.find", "Editor search", "Поиск в редакторе";
    SCOPE_MODALS_PROMPT, screen, "modals.prompt", "Save prompt", "Подтверждение сохранения";
    SCOPE_BRANCHES_SNAPSHOT, screen, "branches.snapshot", "Branch snapshot", "Снимок ветки";
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActiveEditorKind {
    Source,
    Markdown,
}
pub fn scope_for_screen(screen: Screen, edit_mode: Option<ActiveEditorKind>) -> &'static str {
    match edit_mode {
        Some(ActiveEditorKind::Source) => SCOPE_SOURCE_EDITOR.id,
        Some(ActiveEditorKind::Markdown) => SCOPE_MARKDOWN_EDITOR.id,
        None => match screen {
            Screen::Agents => SCOPE_AGENTS.id,
            Screen::Projects => SCOPE_PROJECTS.id,
            Screen::Bookmarks => SCOPE_BOOKMARKS.id,
            Screen::Contribute => SCOPE_CONTRIB.id,
            Screen::Files => SCOPE_FILES.id,
            Screen::Commit => SCOPE_COMMIT.id,
            Screen::Log => SCOPE_LOG.id,
            Screen::Worktrees => SCOPE_WORKTREES.id,
            Screen::Branches => SCOPE_BRANCHES.id,
            Screen::Tree => SCOPE_TREE.id,
            Screen::Repos => SCOPE_REPOS.id,
            Screen::Network => SCOPE_NETWORK.id,
            Screen::Settings => SCOPE_SETTINGS.id,
        },
    }
}
pub fn screen_for_scope(scope_id: &str) -> Option<Screen> {
    let root = scope_id.split('.').next()?;
    Screen::ORDER
        .into_iter()
        .find(|&s| scope_for_screen(s, None) == root)
}
