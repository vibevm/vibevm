#![deny(unsafe_code)]
use super::PageDecl;
use crate::commands::prefs::tui::form::git;
use crate::commands::tg_i18n::UiLang;

pub(crate) const GROUP: &str = "vibe.prefs.git";
pub(crate) const ID: &str = "vibe.git";
pub(crate) const KEYS: [&str; 16] = [
    "vibe.git.commit-mode",
    "vibe.git.accept-commits-immediately",
    "vibe.git.accept-message-template",
    "vibe.git.accept-run-hooks",
    "vibe.git.delete-empty-inactive-on-commit",
    "agents.git.branch_prefix_strategy",
    "agents.git.compare_against_upstream",
    "agents.git.update_local_base_branch",
    "agents.git.auto_rename_branch_from_work",
    "agents.git.ai_actions_enabled",
    "agents.git.pr_auto_refresh",
    "agents.git.pr_default_draft",
    "agents.git.pr_default_open_after_create",
    "agents.git.pr_default_use_template",
    "agents.git.source_control_view_mode",
    "agents.git.source_control_group_order",
];
pub(crate) fn label(i: usize, l: UiLang) -> &'static str {
    match i {
        0 => l.tr("Prepare commit", "Как готовить коммит"),
        1 => l.tr("Accept on hunk", "«Принять» на куске"),
        2 => l.tr(
            "Accept-now message template",
            "Шаблон сообщения «Принять сразу»",
        ),
        3 => l.tr("Hooks on immediate accept", "Хуки при «Принять сразу»"),
        4 => l.tr("Empty changelist", "Пустой список изменений"),
        5 => l.tr("Branch prefix strategy", "Префикс ветки"),
        6 => l.tr(
            "Compare against upstream",
            "Сравнивать с вышестоящей веткой",
        ),
        7 => l.tr(
            "Update local base branch",
            "Обновлять локальную базовую ветку",
        ),
        8 => l.tr("Rename branch from work", "Переименовывать ветку по работе"),
        9 => l.tr("Enable AI actions", "Действия с ИИ"),
        10 => l.tr("PR auto-refresh", "Автообновление запросов на слияние"),
        11 => l.tr("Create draft PRs", "Создавать черновики запросов"),
        12 => l.tr("Open PR after creation", "Открывать запрос после создания"),
        13 => l.tr("Use PR template", "Использовать шаблон запроса"),
        14 => l.tr("Source control view", "Вид изменений"),
        15 => l.tr("Source control group order", "Порядок групп изменений"),
        _ => unreachable!(),
    }
}
pub(super) fn page(l: UiLang) -> PageDecl {
    PageDecl::new(
        ID,
        "Git",
        l.tr(
            "Commit preparation and changelists",
            "Подготовка коммита и списки изменений",
        ),
    )
    .with_parent(GROUP)
    .with_keys(&KEYS)
    .with_body(git::body)
}

#[test]
fn localized_git_title() {
    for l in [UiLang::En, UiLang::Ru] {
        assert_eq!(page(l).display_name, "Git");
    }
}
