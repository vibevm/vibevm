#![deny(unsafe_code)]
//! The built-in page declarations over the `vibe.tree.*` preference keys
//! (PROP-041 §2, built on PROP-040's data layer + PROP-037 §9's declared
//! schema). The settings the `vibe tree` TUI already owns — palette, tier,
//! mode, sort, shape, static-first — each become a page in the registry,
//! grouped under an "Appearance" / "Tree" pair so the user finds them in the
//! settings tree.
//!
//! This is the one place the settings TUI's page set is declared; the registry
//! ([`super::registry`]) turns it into the tree, and adding a page means adding
//! a declaration here — no further wiring (the registry is introspectable,
//! PROP-041 §2 `#registry-is-introspectable`). Each page's `keys` are the
//! `vibe.tree.*` dotted paths declared in the tree TUI's settings cell
//! ([`crate::commands::tree::tui::settings`]); the origin hint (§3
//! `#tree-shows-origin-hint`) reads them through `ResolvedPrefs::inspect`.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#registry");

#[path = "settings_editor_pages.rs"]
pub(in crate::commands) mod editor;
#[path = "settings_git_page.rs"]
pub(crate) mod git;
use super::form::default_body;
use super::registry::{PageDecl, PageRegistry};
use crate::commands::tree::tui::settings::ui_prefs::{
    AUTO_THRESHOLD, COLOR_HEURISTIC, DEFAULT_MODE, DEFAULT_VIEW, DIFF_EXTERNAL_TOOL,
    EDITOR_MINIMAP_STYLE, EDITOR_MINIMAP_VISIBLE, EDITOR_MINIMAP_WIDTH, EDITOR_PREFER_EXTERNAL,
    FAMILY_MODE, KEYBOARD_CUSTOM_SHIFT_DIGITS, KEYBOARD_HINT_DISMISSED, KEYBOARD_LAYOUTS,
    MONOCHROME_ROLE, RIGHT_PANE_VISIBLE, SPLIT_PERCENT, TREE_COLUMNS, TREEMAP_METRIC,
};

// ── the group ids (stable, #stable-id-law) ───────────────────────────────────

/// The "Appearance" group — presentation keys (palette + rendering tier).
pub const GROUP_APPEARANCE: &str = "vibe.prefs.appearance";

pub const GROUP_KEYBOARD: &str = "vibe.prefs.keyboard";
pub const PAGE_KEYBOARD_SHORTCUTS: &str = "vibe.prefs.keyboard.shortcuts";
pub const PAGE_KEYBOARD_TERMINAL_KEYS: &str = "vibe.prefs.keyboard.terminal-keys";
pub const LEGACY_PAGE_APPEARANCE_KEYBOARD: &str = "vibe.prefs.appearance.keyboard";

pub fn canonical_page_id(id: &str) -> &str {
    match id {
        LEGACY_PAGE_APPEARANCE_KEYBOARD => PAGE_KEYBOARD_TERMINAL_KEYS,
        _ => id,
    }
}

/// Worktree family colors, view and grouping.
pub const GROUP_WORKTREES: &str = "vibe.prefs.worktrees";

/// Tree display mode, sort, shape and block order.
pub const GROUP_TREE: &str = "vibe.prefs.tree";

pub const GROUP_AGENTS: &str = "vibe.prefs.agents";

/// The "Spots" group — Telegram accounts, Spot repositories, and Spot package buffer (`PROP-088`).
pub const GROUP_SPOT: &str = "vibe.prefs.spot";

// ── the vibe.tree.* key paths (mirrors tree/tui/settings consts) ─────────────

/// The palette key (mirrors `tree::tui::settings::KEY_PALETTE`).
const KEY_PALETTE: &str = "vibe.tree.palette";
/// The tier-override key.
const KEY_TIER: &str = "vibe.tree.tier";
/// The display-mode key.
const KEY_MODE: &str = "vibe.tree.mode";
/// The row-ordering key.
const KEY_SORT: &str = "vibe.tree.sort";
/// The tree-shape key.
const KEY_SHAPE: &str = "vibe.tree.shape";
/// The static-first block-order key.
const KEY_STATIC_FIRST: &str = "vibe.tree.static-first";

pub(crate) fn terminal_keys_description(l: crate::commands::tg_i18n::UiLang) -> &'static str {
    l.tr(
        "Keyboard layouts and terminal key detection.",
        "Раскладки клавиатуры и проверка клавиш терминала.",
    )
}

/// Declare the built-in groups and their lazily constructed pages.
pub fn builtin_registry() -> PageRegistry {
    PageRegistry::from(builtin_pages())
}

/// The built-in page declarations, in a stable registration order (groups
/// before their children so the registry's parent-resolution sees them). The
/// group declarations carry no body — a group is never opened (it folds);
/// each leaf's body is the default §4 form, built on first open.
pub const GENERAL: &str = "vibe.prefs.general";
pub fn builtin_pages() -> Vec<PageDecl> {
    let l = crate::commands::tg_i18n::current_lang();
    let mut pages = vec![
        PageDecl::new(GENERAL, "General", "").with_weight(1),
        // ── Appearance group ────────────────────────────────────────────────
        PageDecl::new(
            GROUP_APPEARANCE,
            "Appearance",
            "How the Vibe Tree looks — colour palette and rendering richness.",
        )
        .with_weight(10),
        PageDecl::new(
            "vibe.prefs.appearance.palette",
            "Palette",
            "The colour palette (rose-pine, catppuccin-mocha, …).",
        )
        .with_parent(GROUP_APPEARANCE)
        .with_weight(10)
        .with_keys(&[KEY_PALETTE])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.appearance.syntax-highlighting",
            "Syntax highlighting",
            "Choose a syntax theme for the source editor.",
        )
        .with_parent(GROUP_APPEARANCE)
        .with_weight(15)
        .with_keys(&["vibe.tree.syntax-theme"])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.appearance.tier",
            "Rendering tier",
            "Colour-depth override (0=mono … 3=truecolour); absent = auto-detect.",
        )
        .with_parent(GENERAL)
        .with_weight(2)
        .with_keys(&[KEY_TIER])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.appearance.language",
            "Language / Язык",
            "CLI/TUI interface language (en, ru)",
        )
        .with_parent(GENERAL)
        .with_weight(1)
        .with_keys(&[crate::commands::tree::tui::settings::KEY_UI_LANGUAGE])
        .with_body(|decl, ctx| {
            let mut body = default_body(decl, ctx);
            body.form.write_layer = vibe_settings::loader::Layer::L1;
            body
        }),
        PageDecl::new(git::GROUP, "Git", "").with_weight(35),
        git::page(l),
        PageDecl::new(editor::GROUP, "Editor", "").with_weight(14),
        editor::appearance(),
        PageDecl::new(
            "vibe.prefs.appearance.editor",
            "Code editor",
            "Default writing measure for newly opened documents.",
        )
        .with_parent(editor::GROUP)
        .with_weight(20)
        .with_keys(&[
            "vibe.editor.width",
            "vibe.editor.zen-focus-dim",
            EDITOR_MINIMAP_STYLE,
            EDITOR_MINIMAP_WIDTH,
            EDITOR_MINIMAP_VISIBLE,
            EDITOR_PREFER_EXTERNAL,
            DIFF_EXTERNAL_TOOL,
        ])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.appearance.startup-mode",
            "Startup mode",
            l.tr(
                "Choose how the workspace opens.",
                "Выберите вид рабочей области при запуске.",
            ),
        )
        .with_parent(GENERAL)
        .with_weight(3)
        .with_keys(&[DEFAULT_MODE])
        .with_body(default_body),
        PageDecl::new(
            GROUP_KEYBOARD,
            l.tr("Keyboard", "Клавиатура"),
            l.tr(
                "Shortcuts and terminal keys.",
                "Сочетания клавиш и клавиши терминала.",
            ),
        )
        .with_weight(15),
        PageDecl::new(
            PAGE_KEYBOARD_SHORTCUTS,
            l.tr("Shortcuts", "Сочетания клавиш"),
            l.tr(
                "Workspace keyboard shortcuts.",
                "Сочетания клавиш рабочего пространства.",
            ),
        )
        .with_parent(GROUP_KEYBOARD)
        .with_weight(10),
        PageDecl::new(
            PAGE_KEYBOARD_TERMINAL_KEYS,
            l.tr("Terminal keys", "Клавиши терминала"),
            terminal_keys_description(l),
        )
        .with_parent(GROUP_KEYBOARD)
        .with_weight(20)
        .with_keys(&[
            KEYBOARD_LAYOUTS,
            KEYBOARD_CUSTOM_SHIFT_DIGITS,
            KEYBOARD_HINT_DISMISSED,
        ])
        .with_body(default_body),
        PageDecl::new(
            GROUP_WORKTREES,
            "Worktrees",
            l.tr(
                "Worktree colors and views.",
                "Цвета и представления рабочих деревьев.",
            ),
        )
        .with_weight(40),
        PageDecl::new(
            "vibe.prefs.worktrees.color",
            "Color",
            l.tr(
                "Family colors or one semantic color.",
                "Цвета семейств или единый цвет.",
            ),
        )
        .with_weight(10)
        .with_parent(GROUP_WORKTREES)
        .with_keys(&[COLOR_HEURISTIC, MONOCHROME_ROLE])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.worktrees.view",
            "View",
            l.tr(
                "Default layout and family grouping.",
                "Представление по умолчанию и группировка по семействам.",
            ),
        )
        .with_weight(20)
        .with_parent(GROUP_WORKTREES)
        .with_keys(&[
            DEFAULT_VIEW,
            FAMILY_MODE,
            RIGHT_PANE_VISIBLE,
            SPLIT_PERCENT,
            AUTO_THRESHOLD,
            TREEMAP_METRIC,
            TREE_COLUMNS,
        ])
        .with_body(default_body),
        // ── Tree group ──────────────────────────────────────────────────────
        PageDecl::new(
            GROUP_TREE,
            "Tree",
            "How the Vibe Tree lays out and orders its rows.",
        )
        .with_weight(20),
        PageDecl::new(
            "vibe.prefs.tree.mode",
            "Display mode",
            "The display mode (all, sub-tables, tabs).",
        )
        .with_parent(GROUP_TREE)
        .with_weight(10)
        .with_keys(&[KEY_MODE])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.tree.sort",
            "Row ordering",
            "The row ordering (topological, alphabetical).",
        )
        .with_parent(GROUP_TREE)
        .with_weight(20)
        .with_keys(&[KEY_SORT])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.tree.shape",
            "Tree shape",
            "The forest shape (members-as-roots, load-type-forest, pruned-tree).",
        )
        .with_parent(GROUP_TREE)
        .with_weight(30)
        .with_keys(&[KEY_SHAPE])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.tree.static-first",
            "Block order",
            "Whether `static` sorts before `dynamic` in the partitioned modes.",
        )
        .with_parent(GROUP_TREE)
        .with_weight(40)
        .with_keys(&[KEY_STATIC_FIRST])
        .with_body(default_body),
        // ── Spot group (PROP-088) ───────────────────────────────────────────
        PageDecl::new(
            GROUP_SPOT,
            l.tr("Spots", "Споты"),
            l.tr(
                "Telegram user accounts, Spot repositories, and package buffer CRUD.",
                "Учётные записи Telegram, репозитории и пакеты Spot.",
            ),
        )
        .with_weight(30),
        PageDecl::new(
            "vibe.prefs.spot.accounts",
            l.tr("Telegram Accounts", "Учётные записи Telegram"),
            l.tr(
                "Manage local Telegram user sessions, portable default, and cache clearing.",
                "Локальные сеансы Telegram, учётная запись по умолчанию и очистка кэша.",
            ),
        )
        .with_parent(GROUP_SPOT)
        .with_weight(10)
        .with_body(super::spot_pages::body),
        PageDecl::new(
            "vibe.prefs.spot.repositories",
            l.tr("Spot Repos", "Спотовые репозитории"),
            l.tr(
                "Create, import, edit routes/depth, and remove Spot repositories.",
                "Создание и импорт репозиториев, настройка маршрутов и глубины истории.",
            ),
        )
        .with_parent(GROUP_SPOT)
        .with_weight(20)
        .with_body(super::spot_pages::body),
        PageDecl::new(
            "vibe.prefs.spot.packages",
            l.tr("Spot Packs", "Спотовые пакеты"),
            l.tr(
                "Browse discovered window buffer, inspect redirects, and run package CRUD.",
                "Просмотр найденных версий пакетов и перенаправлений.",
            ),
        )
        .with_parent(GROUP_SPOT)
        .with_weight(30)
        .with_body(super::spot_pages::body),
        PageDecl::new(
            "vibe.prefs.spot.cache",
            l.tr("Local Cache", "Локальный кэш"),
            l.tr(
                "Inspect local snapshots, select cleanup, warm and restore repositories.",
                "Просмотр снимков, выборочная очистка, прогрев и восстановление репозиториев.",
            ),
        )
        .with_parent(GROUP_SPOT)
        .with_weight(40)
        .with_body(super::spot_pages::body),
    ];
    pages.extend(super::vibemux_pages::pages(l));
    pages.extend(super::settings_agents_pages::pages(l));
    pages
}

/// Translate built-in names only, leaving contributed names intact.
pub(crate) fn localized_page_name<'a>(
    id: &str,
    name: &'a str,
    lang: crate::commands::tg_i18n::UiLang,
) -> &'a str {
    if let Some(title) = super::settings_agents_pages::title(id, lang) {
        return title;
    }
    if id != super::vibemux_pages::GROUP_VIBEMUX
        && let Some(i) = super::vibemux_pages::index(id)
    {
        return super::vibemux_pages::title(i, lang);
    }
    match (id, name) {
        (GENERAL, _) => lang.tr("General", "Общие"),
        (git::ID, _) => lang.tr("Commits", "Коммиты"),
        ("vibe.prefs.appearance.startup-mode", "Startup mode" | "Режим запуска") => {
            lang.tr("Startup mode", "Режим запуска")
        }
        (GROUP_WORKTREES, "Worktrees" | "Рабочие деревья") => {
            lang.tr("Worktrees", "Рабочие деревья")
        }
        ("vibe.prefs.worktrees.color", "Color" | "Цвет") => lang.tr("Color", "Цвет"),
        ("vibe.prefs.worktrees.view", "View" | "Вид") => lang.tr("View", "Вид"),

        (GROUP_KEYBOARD, "Keyboard" | "Клавиатура") => lang.tr("Keyboard", "Клавиатура"),
        (PAGE_KEYBOARD_SHORTCUTS, "Shortcuts" | "Сочетания клавиш") => {
            lang.tr("Shortcuts", "Сочетания клавиш")
        }
        (PAGE_KEYBOARD_TERMINAL_KEYS, "Terminal keys" | "Клавиши терминала") => {
            lang.tr("Terminal keys", "Клавиши терминала")
        }
        (editor::GROUP, _) => lang.tr("Editor", "Редактор"),
        (editor::PAGE, _) => lang.tr("Editor appearance", "Оформление"),
        ("vibe.prefs.appearance.editor", _) => lang.tr("Code editor", "Редактор кода"),
        (GROUP_APPEARANCE, "Appearance") => lang.tr("Appearance", "Внешний вид"),
        ("vibe.prefs.appearance.language", "Language / Язык") => {
            lang.tr("Language / Язык", "Язык")
        }
        ("vibe.prefs.spot.accounts", "Telegram Accounts" | "Учётные записи Telegram") => {
            lang.tr("Telegram Accounts", "Учётные записи Telegram")
        }
        ("vibe.prefs.spot.repositories", "Spot Repos" | "Спотовые репозитории") => {
            lang.tr("Spot Repos", "Спотовые репозитории")
        }
        ("vibe.prefs.spot.packages", "Spot Packs" | "Спотовые пакеты") => {
            lang.tr("Spot Packs", "Спотовые пакеты")
        }
        ("vibe.prefs.spot.cache", "Local Cache" | "Локальный кэш") => {
            lang.tr("Local Cache", "Локальный кэш")
        }
        (GROUP_SPOT, "Spots" | "Споты" | "Spot") => lang.tr("Spots", "Споты"),
        (GROUP_TREE, "Tree") => lang.tr("Tree", "Дерево"),
        ("vibe.prefs.appearance.syntax-highlighting", "Syntax highlighting") => {
            lang.tr("Syntax highlighting", "Подсветка синтаксиса")
        }
        ("vibe.prefs.appearance.palette", "Palette") => lang.tr("Palette", "Палитра"),
        ("vibe.prefs.appearance.tier", "Rendering tier") => {
            lang.tr("Rendering tier", "Уровень отображения")
        }
        ("vibe.prefs.tree.mode", "Display mode") => lang.tr("Display mode", "Режим отображения"),
        ("vibe.prefs.tree.sort", "Row ordering") => lang.tr("Row ordering", "Порядок строк"),
        ("vibe.prefs.tree.shape", "Tree shape") => lang.tr("Tree shape", "Форма дерева"),
        ("vibe.prefs.tree.static-first", "Block order") => lang.tr("Block order", "Порядок блоков"),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::super::registry::{OTHER_GROUP_ID, PageScope};
    use super::*;

    #[test]
    fn spot_names_switch_language_in_both_directions() {
        use crate::commands::tg_i18n::UiLang;
        for (id, en, ru) in [
            (GROUP_SPOT, "Spots", "Споты"),
            (
                "vibe.prefs.spot.accounts",
                "Telegram Accounts",
                "Учётные записи Telegram",
            ),
            (
                "vibe.prefs.spot.repositories",
                "Spot Repos",
                "Спотовые репозитории",
            ),
            ("vibe.prefs.spot.packages", "Spot Packs", "Спотовые пакеты"),
            ("vibe.prefs.spot.cache", "Local Cache", "Локальный кэш"),
        ] {
            assert_eq!(localized_page_name(id, en, UiLang::Ru), ru);
            assert_eq!(localized_page_name(id, ru, UiLang::En), en);
        }
        assert_eq!(
            localized_page_name(GROUP_SPOT, "Contributed name", UiLang::Ru),
            "Contributed name"
        );
    }

    /// The 38 leaves include the embedded Restore and History pages.
    #[test]
    fn builtin_registry_has_ten_groups_and_thirty_five_leaf_pages() {
        let r = builtin_registry();
        assert_eq!(r.pages().len(), 48);
        let leaves = r.pages().iter().filter(|d| d.parent_id.is_some()).count();
        assert_eq!(leaves, 38);
    }

    #[test]
    fn builtin_tree_resolves_ten_groups_with_their_children() {
        let r = builtin_registry();
        let roots = r.tree(true);
        // No unresolved parents → no synthetic "Other".
        assert!(
            !roots.iter().any(|n| n.id == OTHER_GROUP_ID),
            "built-in pages resolve cleanly, no Other group"
        );
        assert!(roots.iter().all(|n| n.is_group));
        let group_ids: Vec<&str> = roots.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(
            group_ids,
            [
                GENERAL,
                GROUP_APPEARANCE,
                editor::GROUP,
                GROUP_KEYBOARD,
                GROUP_TREE,
                GROUP_AGENTS,
                super::super::vibemux_pages::GROUP_VIBEMUX,
                GROUP_SPOT,
                git::GROUP,
                GROUP_WORKTREES
            ]
        );
        // Appearance has language + palette + syntax highlighting + tier; Tree has mode + sort + shape + static-first;
        // Spot has accounts + repositories + packages + local cache.
        let appearance = roots.iter().find(|n| n.id == GROUP_APPEARANCE).unwrap();
        assert_eq!(appearance.children.len(), 2);
        let keyboard = &roots[3];
        assert_eq!(
            keyboard
                .children
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>(),
            [PAGE_KEYBOARD_SHORTCUTS, PAGE_KEYBOARD_TERMINAL_KEYS]
        );
        let tree = roots.iter().find(|n| n.id == GROUP_TREE).unwrap();
        assert_eq!(tree.children.len(), 4);
        let worktrees = roots.iter().find(|n| n.id == GROUP_WORKTREES).unwrap();
        assert_eq!(worktrees.children.len(), 2);
        let spot = roots.iter().find(|n| n.id == GROUP_SPOT).unwrap();
        assert_eq!(spot.children.len(), 4);
    }

    #[test]
    fn wtw1_pref_pages_render_defaults_with_typed_controls() {
        use super::super::{form::control::FieldControl, registry::BodyCtx};
        use crate::commands::tree::tui::settings::build_schema;
        let schema = build_schema();
        let prefs = vibe_settings::resolver::resolve(
            Default::default(),
            &schema,
            Default::default(),
            Default::default(),
        );
        let ctx = BodyCtx {
            prefs: &prefs,
            schema: &schema,
            has_project: false,
        };
        let pages = builtin_pages();
        for (page, keys) in [
            ("vibe.prefs.appearance.startup-mode", &[DEFAULT_MODE][..]),
            (
                "vibe.prefs.worktrees.color",
                &[COLOR_HEURISTIC, MONOCHROME_ROLE],
            ),
            (
                "vibe.prefs.worktrees.view",
                &[
                    DEFAULT_VIEW,
                    FAMILY_MODE,
                    RIGHT_PANE_VISIBLE,
                    SPLIT_PERCENT,
                    AUTO_THRESHOLD,
                    TREEMAP_METRIC,
                    TREE_COLUMNS,
                ],
            ),
        ] {
            let decl = pages.iter().find(|p| p.id == page).unwrap();
            let form = (decl.body)(decl, &ctx).form;
            assert_eq!(form.fields.len(), keys.len());
            for (field, key) in form.fields.iter().zip(keys) {
                assert_eq!(&field.key, key);
                match *key {
                    SPLIT_PERCENT | AUTO_THRESHOLD | TREE_COLUMNS => {
                        assert!(matches!(field.control, FieldControl::Text { .. }))
                    }
                    DEFAULT_MODE | MONOCHROME_ROLE | DEFAULT_VIEW | TREEMAP_METRIC => {
                        assert!(matches!(field.control, FieldControl::Selection(_)))
                    }
                    _ => assert!(matches!(field.control, FieldControl::Toggle(true))),
                }
                assert_eq!(Some(&field.control.current_value()), prefs.get(key));
            }
        }
    }

    #[test]
    fn each_leaf_page_carries_its_preference_keys() {
        let r = builtin_registry();
        let palette = r
            .pages()
            .iter()
            .find(|d| d.id == "vibe.prefs.appearance.palette")
            .unwrap();
        assert_eq!(palette.keys, ["vibe.tree.palette"]);
    }

    #[test]
    fn builtin_pages_are_all_application_scoped() {
        // vibe.tree.* keys are Scope::User (PROP-040 §7) → the pages show in
        // every session, including a no-project (L1-only) session.
        let r = builtin_registry();
        assert!(
            r.pages().iter().all(|d| d.scope == PageScope::Application),
            "every built-in page is application-scoped"
        );
        // The tree is identical with/without a project.
        assert_eq!(r.tree(true).len(), r.tree(false).len());
    }
}
