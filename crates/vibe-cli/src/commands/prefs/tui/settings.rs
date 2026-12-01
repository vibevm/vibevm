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

use super::form::default_body;
use super::registry::{PageDecl, PageRegistry};

// ── the group ids (stable, #stable-id-law) ───────────────────────────────────

/// The "Appearance" group — presentation keys (palette + rendering tier).
pub const GROUP_APPEARANCE: &str = "vibe.prefs.appearance";

/// The "Tree" group — `vibe tree` behaviour keys (mode / sort / shape / order).
pub const GROUP_TREE: &str = "vibe.prefs.tree";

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

/// Declare the built-in page set over `vibe.tree.*` and return the registry
/// (PROP-041 §2). Two groups — "Appearance" (palette + tier) and "Tree" (mode +
/// sort + shape + static-first) — each carrying leaf pages whose `keys` point
/// at the underlying preference paths. Every leaf pins the default lazy body
/// ([`default_body`], §2 `#page-lazy-body` — the §4 form over its keys; no
/// built-in composes a bespoke body). All pages are [`PageScope::Application`]
/// (the `vibe.tree.*` keys are all `Scope::User` in PROP-040 §7, so they show
/// in every session).
pub fn builtin_registry() -> PageRegistry {
    PageRegistry::from(builtin_pages())
}

/// The built-in page declarations, in a stable registration order (groups
/// before their children so the registry's parent-resolution sees them). The
/// two group declarations carry no body — a group is never opened (it folds);
/// each leaf's body is the default §4 form, built on first open.
pub fn builtin_pages() -> Vec<PageDecl> {
    let l = crate::commands::tg_i18n::current_lang();
    vec![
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
            "vibe.prefs.appearance.tier",
            "Rendering tier",
            "Colour-depth override (0=mono … 3=truecolour); absent = auto-detect.",
        )
        .with_parent(GROUP_APPEARANCE)
        .with_weight(20)
        .with_keys(&[KEY_TIER])
        .with_body(default_body),
        PageDecl::new(
            "vibe.prefs.appearance.language",
            "Language / Язык",
            "CLI/TUI interface language (en, ru)",
        )
        .with_parent(GROUP_APPEARANCE)
        .with_weight(30)
        .with_keys(&[crate::commands::tree::tui::settings::KEY_UI_LANGUAGE])
        .with_body(|decl, ctx| {
            let mut body = default_body(decl, ctx);
            body.form.write_layer = vibe_settings::loader::Layer::L1;
            body
        }),
        PageDecl::new(
            "vibe.prefs.appearance.editor",
            "Editor",
            "Default writing measure for newly opened documents.",
        )
        .with_parent(GROUP_APPEARANCE)
        .with_weight(40)
        .with_keys(&["vibe.editor.width", "vibe.editor.column-width"])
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
    ]
}

/// Translate built-in names only, leaving contributed names intact.
pub(crate) fn localized_page_name<'a>(
    id: &str,
    name: &'a str,
    lang: crate::commands::tg_i18n::UiLang,
) -> &'a str {
    match (id, name) {
        ("vibe.prefs.appearance.editor", "Editor") => lang.tr("Editor", "Редактор"),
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

    #[test]
    fn builtin_registry_has_three_groups_and_eleven_leaf_pages() {
        let r = builtin_registry();
        // 3 group declarations (Appearance, Tree, Spot) + 11 leaf pages = 14 declarations.
        assert_eq!(r.pages().len(), 15);
        let leaves = r.pages().iter().filter(|d| d.parent_id.is_some()).count();
        assert_eq!(leaves, 12, "eleven leaf pages under the three groups");
    }

    #[test]
    fn builtin_tree_resolves_three_groups_with_their_children() {
        let r = builtin_registry();
        let roots = r.tree(true);
        // No unresolved parents → no synthetic "Other".
        assert!(
            !roots.iter().any(|n| n.id == OTHER_GROUP_ID),
            "built-in pages resolve cleanly, no Other group"
        );
        let group_ids: Vec<&str> = roots.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(group_ids, [GROUP_APPEARANCE, GROUP_TREE, GROUP_SPOT]);
        // Appearance has language + palette + tier; Tree has mode + sort + shape + static-first;
        // Spot has accounts + repositories + packages + local cache.
        let appearance = roots.iter().find(|n| n.id == GROUP_APPEARANCE).unwrap();
        assert_eq!(appearance.children.len(), 4);
        let tree = roots.iter().find(|n| n.id == GROUP_TREE).unwrap();
        assert_eq!(tree.children.len(), 4);
        let spot = roots.iter().find(|n| n.id == GROUP_SPOT).unwrap();
        assert_eq!(spot.children.len(), 4);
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
