#![deny(unsafe_code)]
use super::super::{Source, shell_dispatch};
use super::*;
use crate::commands::{
    prefs::tui::catalogue::{PREFS_ACTIONS, PrefsActionCtx},
    prefs::tui::settings::{PAGE_KEYBOARD_TERMINAL_KEYS, canonical_page_id},
    tree::tui::{
        input::{TREE_ACTIONS, TreeCtx},
        state::RowNode,
    },
};

pub struct WorkspaceActionCtx {
    pub diff_active: bool,
    pub compare_active: bool,
    pub screen: Screen,
    pub editor_zen: bool,
    pub in_source_editor: bool,
    pub in_markdown_editor: bool,
    pub is_selector: bool,
    pub captures_keys: bool,
    pub has_return_stack: bool,
    pub has_worktree: bool,
    pub has_project_tree: bool,
    pub has_local_cache: bool,
    pub lang: UiLang,
    pub keyboard_page: bool,
    pub dirty_settings: bool,
    pub tree_origin: bool,
}
impl WorkspaceActionCtx {
    pub fn capture(app: &WorkspaceApp) -> Self {
        let source = matches!(app.file_edit.as_ref().map(|f| &f.editor), Some(Source(_)));
        Self {
            screen: app.active,
            compare_active: super::super::compare_ui::current(app).is_some_and(|c| c.listing()),
            diff_active: super::super::compare_ui::current(app).is_some_and(|c| c.diff())
                || (app.active == Screen::Files && !app.file_edit_open() && app.files.pair_open())
                || app.active == Screen::Commit
                    && !app.file_edit_open()
                    && !app.commit.captures()
                    && app.commit.shelf_preview_open().is_none()
                    && app.commit.focus() == super::super::commit::CommitFocus::Diff,
            editor_zen: app.editor_zen(),
            in_source_editor: source,
            in_markdown_editor: !source && app.file_edit_open(),
            is_selector: app.is_selector(),
            captures_keys: shell_dispatch::captures(app)
                || app.jobs_open()
                || app.cache_open()
                || (app.navigation_open() && !app.omni.search.is_open())
                || app.composer_open()
                || app.project_picker.is_some()
                || app.keyboard_modal.is_some(),
            has_return_stack: !app.return_stack.is_empty(),
            has_worktree: app.checkouts.containing(&app.root).is_some(),
            has_project_tree: app.tree.is_some(),
            has_local_cache: match app.active {
                Screen::Network => app.tg.telegram_selected(),
                Screen::Repos => app.repos.cache_shortcut_available(),
                _ => false,
            },
            lang: app.lang,
            keyboard_page: app.settings.as_ref().is_some_and(|s| {
                s.open_page.as_deref().map(canonical_page_id) == Some(PAGE_KEYBOARD_TERMINAL_KEYS)
            }),
            dirty_settings: app
                .settings
                .as_ref()
                .is_some_and(|s| s.has_unsaved_changes()),
            tree_origin: matches!(
                app.tree_origin,
                Some(super::super::TreeOrigin::Worktrees { .. })
            ),
        }
    }
    pub fn live(app: &WorkspaceApp) -> Ctx {
        let mut c = Ctx::new().with(Self::capture(app));
        if let Some(t) = &app.tree {
            c.insert(TreeCtx {
                mode: t.display_mode,
                has_pkg_selection: t
                    .selected_row()
                    .is_some_and(|r| matches!(r.node, RowNode::Package(_))),
            });
        }
        if let Some(s) = &app.settings {
            c.insert(s.action_ctx());
        }
        c
    }
}
pub(super) fn evaluate(ctx: &Ctx, scope: &str, addr: &ActionAddr, cap: Capability) -> Enablement {
    let Some(c) = ctx.get::<WorkspaceActionCtx>() else {
        return Enablement::enabled();
    };
    let disabled = |en, ru| Enablement::disabled(c.lang.tr(en, ru));
    let editor = c.in_source_editor || c.in_markdown_editor;
    let id = addr.name();
    if c.is_selector
        && (cap != Capability::Safe || matches!(id, "picker" | "cache" | "subshell" | "commit"))
    {
        return disabled(
            "Not available in selector mode",
            "Недоступно в режиме выбора",
        );
    }
    if scope == SCOPE_FILES_COMPARE.id {
        return if c.compare_active {
            Enablement::enabled()
        } else {
            disabled(
                "Open directory comparison first",
                "Сначала откройте сравнение каталогов",
            )
        };
    }
    if scope == SCOPE_DIFF.id {
        return if c.diff_active {
            Enablement::enabled()
        } else {
            disabled("Focus a diff first", "Перейдите к сравнению")
        };
    }
    if scope.starts_with("modals") {
        return if c.captures_keys {
            Enablement::enabled()
        } else {
            disabled("Open the dialog first", "Сначала откройте диалог")
        };
    }
    if scope.starts_with("editor.") {
        return if (scope == SCOPE_SOURCE_EDITOR.id && c.in_source_editor)
            || (scope == SCOPE_MARKDOWN_EDITOR.id && c.in_markdown_editor)
        {
            Enablement::enabled()
        } else {
            disabled(
                "Open a file in this editor first",
                "Сначала откройте файл в этом редакторе",
            )
        };
    }
    if c.editor_zen && id == "zen" {
        return disabled(
            "Exit Editor Zen first",
            "Сначала выйдите из дзен-режима редактора",
        );
    }
    if editor && !matches!(id, "search" | "zen") {
        return disabled("Close the editor first", "Сначала закройте редактор");
    }
    if scope.starts_with("everywhere") {
        match id {
            "search" if c.screen == Screen::Settings && c.dirty_settings => {
                return disabled(
                    "Save or reset settings first",
                    "Сохраните или сбросьте изменения",
                );
            }
            "return" if !c.has_return_stack => {
                return disabled("No previous screen", "Нет предыдущего экрана");
            }
            "cache" if !c.has_local_cache => {
                return disabled("Select a local cache first", "Выберите локальный кэш");
            }
            "containing" if !c.has_worktree => {
                return disabled("No containing worktree", "Рабочее дерево не найдено");
            }
            "screen.tree" if !c.has_project_tree => {
                return disabled("Open a project first", "Сначала откройте проект");
            }
            "subshell" | "commit" if !c.screen.is_slot_screen() => {
                return disabled(
                    "Available on Files, Commit, Log, Worktrees or Branches",
                    "Доступно на экранах файлов, коммита, истории, рабочих деревьев и веток",
                );
            }
            "picker" if !matches!(c.screen, Screen::Tree | Screen::Repos | Screen::Contribute) => {
                return disabled(
                    "Available on Project Tree, Repositories or Contributions",
                    "Доступно в дереве проекта, репозиториях и публикациях",
                );
            }
            "next" | "settings" if c.screen.is_slot_screen() => {
                return disabled(
                    "This screen owns the function key",
                    "Клавиша используется текущим экраном",
                );
            }
            _ => {}
        }
    } else if screen_for_scope(scope) != Some(c.screen) {
        return disabled(
            "Switch to the indicated screen",
            "Перейдите на указанный экран",
        );
    }
    if scope == "settings.keyboard"
        && !c.keyboard_page
        && !matches!(id, "keyboard.probe" | "keyboard.assistant")
    {
        return disabled("Open Keyboard settings", "Откройте настройки клавиатуры");
    }
    if scope == "tree" && id == "origin" && !c.tree_origin {
        return disabled(
            "Open the project from Worktrees",
            "Откройте проект из рабочих деревьев",
        );
    }
    if c.captures_keys && !scope.contains('.') {
        return disabled("Finish the current input first", "Сначала завершите ввод");
    }
    let unavailable = || {
        disabled(
            "Unavailable for this selection",
            "Недоступно для выбранного элемента",
        )
    };
    if scope == "tree"
        && let Some(t) = ctx.get::<TreeCtx>()
        && let Some(a) = TREE_ACTIONS.iter().find(|a| a.addr == addr.to_string())
        && !(a.enablement)(t).enabled
    {
        return unavailable();
    }
    if scope == "settings"
        && let Some(s) = ctx.get::<PrefsActionCtx>()
        && let Some(a) = PREFS_ACTIONS.iter().find(|a| a.addr == addr.to_string())
        && !(a.enablement)(s).enabled
    {
        return unavailable();
    }
    Enablement::enabled()
}
