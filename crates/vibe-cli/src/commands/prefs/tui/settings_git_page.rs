#![deny(unsafe_code)]
use super::PageDecl;
use crate::commands::prefs::tui::form::git;
use crate::commands::tg_i18n::UiLang;

pub(crate) const GROUP: &str = "vibe.prefs.git";
pub(crate) const ID: &str = "vibe.git";
pub(crate) const KEYS: [&str; 5] = [
    "vibe.git.commit-mode",
    "vibe.git.accept-commits-immediately",
    "vibe.git.accept-message-template",
    "vibe.git.accept-run-hooks",
    "vibe.git.delete-empty-inactive-on-commit",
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
