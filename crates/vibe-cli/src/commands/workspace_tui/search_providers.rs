//! In-memory Telegram, settings, and tree providers for workspace search.
//! Startup preparation is explicit; collecting results never reads files.
use std::collections::BTreeSet;

use super::{
    Screen, WorkspaceApp,
    search_everywhere::{Category, Item, Target},
};
use crate::commands::prefs::tui::{
    registry::PageScope,
    settings::{
        LEGACY_PAGE_APPEARANCE_KEYBOARD, PAGE_KEYBOARD_SHORTCUTS, PAGE_KEYBOARD_TERMINAL_KEYS,
        localized_page_name,
    },
    state::{PrefsApp, PrefsCtx},
};
use crate::commands::tree::tui::state::App as TreeApp;
use crate::commands::{prefs, tg_i18n::UiLang};
use anyhow::Result;

/// Initialize cold snapshots once on startup/reload, never from a draw function.
/// No settings body is opened, so existing or cached form drafts are untouched.
pub(super) fn prepare(app: &mut WorkspaceApp) -> Result<()> {
    app.activate_contrib();
    app.tg.prepare_search();
    prepare_settings(app)
}
pub(super) fn prepare_settings(app: &mut WorkspaceApp) -> Result<()> {
    if app.settings.is_none() {
        let loaded = prefs::load(&app.root)?;
        let resolved = vibe_settings::resolver::resolve(
            loaded.raw,
            &loaded.schema,
            toml::Table::new(),
            toml::Table::new(),
        );
        let mut settings = PrefsApp::new(
            resolved,
            loaded.schema,
            PrefsCtx::new(app.tree.is_some() || app.root.join(".vibe").is_dir()),
        );
        settings.bind_paths(loaded.paths.l1, loaded.paths.l2, loaded.paths.l3);
        settings.select_first();
        app.settings = Some(settings);
    }
    Ok(())
}

/// Poll on every shell tick, including while Telegram has never been visited.
pub(super) fn poll(app: &mut WorkspaceApp) -> bool {
    app.tg.poll_search()
}

pub(super) fn collect(app: &WorkspaceApp) -> Vec<Item> {
    let mut items = vec![Item {
        title: "Telegram".into(),
        subtitle: app
            .lang
            .tr(
                "Network transport · local accounts",
                "Сетевой транспорт · локальные аккаунты",
            )
            .into(),
        aliases: vec!["network сеть telegram tg телеграм аккаунты accounts".into()],
        category: Category::Telegram,
        target: Target::Telegram {
            account: None,
            repo: None,
        },
    }];
    items.extend(app.tg.search_entries(app.lang).into_iter().map(|entry| Item {
        title: entry.title,
        subtitle: entry.subtitle,
        aliases: vec!["network сеть telegram tg телеграм account аккаунт repository репозиторий daemon демон cache кэш кеш".into()],
        category: Category::Telegram,
        target: Target::Telegram { account: entry.account, repo: entry.repo },
    }));
    items.extend(app.tg.torrent_search_entries().into_iter().map(
        |(title, subtitle, info_hash)| Item {
            title,
            subtitle,
            aliases: vec![
                "network torrent bittorrent bt magnet сеть торрент торренты".into(),
                info_hash.clone(),
            ],
            category: Category::Telegram,
            target: Target::Torrent { info_hash },
        },
    ));
    contrib_items(app, &mut items);
    if let Some(settings) = &app.settings {
        settings_items(settings, app.lang, &mut items);
    }
    if let Some(tree) = &app.tree {
        tree_items(tree, app.lang, &mut items);
    }
    items
}

fn contrib_items(app: &WorkspaceApp, items: &mut Vec<Item>) {
    for area in &app.contrib.store.areas {
        let title = if area.id == "everything" {
            app.lang.tr("Everything", "Всё")
        } else {
            &area.name
        };
        let target = |package| Target::Contrib {
            area: area.id.clone(),
            package,
        };
        let aliases = vec![
            "contribute contributor area package контрибьютор область пакет".into(),
            area.name.clone(),
            area.id.clone(),
            if area.id == "everything" {
                "Everything Всё".into()
            } else {
                String::new()
            },
        ];
        items.push(Item {
            title: title.into(),
            subtitle: app
                .lang
                .tr("Contribute area", "Область контрибьютора")
                .into(),
            aliases: aliases.clone(),
            category: Category::Contrib,
            target: target(None),
        });
        for id in &area.package_ids {
            if let Some(package) = app
                .contrib
                .store
                .managed_packages
                .iter()
                .find(|p| &p.id == id)
            {
                let coordinate = app.contrib.coordinate(id).unwrap_or(&package.id);
                let mut package_aliases = aliases.clone();
                package_aliases.push(package.path.clone());
                package_aliases.push(package.id.clone());
                items.push(Item {
                    title: coordinate.into(),
                    subtitle: format!("{} · {}", title, package.path),
                    aliases: package_aliases,
                    category: Category::Contrib,
                    target: target(Some(package.id.clone())),
                });
            }
        }
    }
}

fn settings_items(app: &PrefsApp, lang: UiLang, items: &mut Vec<Item>) {
    for page in app.registry.pages() {
        if page.scope == PageScope::Project && !app.ctx.has_project {
            continue;
        }
        let en = localized_page_name(&page.id, &page.display_name, UiLang::En);
        let ru = localized_page_name(&page.id, &page.display_name, UiLang::Ru);
        let title = localized_page_name(&page.id, &page.display_name, lang).to_owned();
        let mut aliases = vec![
            en.into(),
            ru.into(),
            page.id.clone(),
            page.description.clone(),
            "settings preferences настройки параметры".into(),
        ];
        let extra: &[&str] = match page.id.as_str() {
            PAGE_KEYBOARD_SHORTCUTS => &[
                "keyboard shortcuts",
                "hotkeys",
                "keymap",
                "клавиши",
                "сочетания",
                "горячие клавиши",
            ],
            PAGE_KEYBOARD_TERMINAL_KEYS => &[
                "keyboard layout",
                "раскладка клавиатуры",
                "Keyboard & Terminal Keys",
                "Клавиатура и клавиши",
                LEGACY_PAGE_APPEARANCE_KEYBOARD,
            ],
            _ => &[],
        };
        aliases.extend(extra.iter().map(|s| s.to_string()));
        items.push(Item {
            title: title.clone(),
            subtitle: page.id.clone(),
            aliases: aliases.clone(),
            category: Category::Setting,
            target: Target::Setting {
                page: page.id.clone(),
                key: None,
            },
        });
        for key in &page.keys {
            let mut aliases = aliases.clone();
            aliases.push(key.clone());
            if let Some(meta) = app.schema.get(key) {
                aliases.push(meta.description.clone());
            }
            let value = safe_value(app, key);
            items.push(Item {
                title: format!("{title} · {key}"),
                subtitle: value
                    .map(|v| format!("{key} = {v}"))
                    .unwrap_or_else(|| key.clone()),
                aliases,
                category: Category::Setting,
                target: Target::Setting {
                    page: page.id.clone(),
                    key: Some(key.clone()),
                },
            });
        }
    }
}

/// Only public, enum-like built-in values are projected. Never stringify an
/// arbitrary preference: future contributed schemas may contain credentials.
fn safe_value(app: &PrefsApp, key: &str) -> Option<String> {
    let value = app.prefs.get(key)?;
    let allowed: &[&str] = match key {
        "vibe.ui.language" => &["en", "ru"],
        "vibe.tree.palette" => &[
            "rose-pine",
            "rose-pine-moon",
            "rose-pine-dawn",
            "catppuccin-latte",
            "catppuccin-frappe",
            "catppuccin-macchiato",
            "catppuccin-mocha",
            "misanthropic-light",
            "misanthropic-dark",
            "midnight",
        ],
        "vibe.tree.mode" => &["all", "sub-tables", "tabs"],
        "vibe.tree.sort" => &["topological", "alphabetical"],
        "vibe.tree.shape" => &["members-as-roots", "load-type-forest", "pruned-tree"],
        "vibe.tree.static-first" => return value.as_bool().map(|v| v.to_string()),
        "vibe.tree.tier" => &["auto", "0", "1", "2", "3"],
        _ => return None,
    };
    value
        .as_str()
        .filter(|v| allowed.contains(v))
        .map(str::to_owned)
}

fn tree_items(app: &TreeApp, lang: UiLang, items: &mut Vec<Item>) {
    let mut ids = BTreeSet::new();
    for package in &app.tree.packages {
        ids.insert(package.id.clone());
        items.push(Item {
            title: package.id.clone(),
            subtitle: format!("{} · {}", package.version, package.kind),
            aliases: vec![
                package.group.clone(),
                package.name.clone(),
                "tree package node дерево пакет узел".into(),
            ],
            category: Category::Tree,
            target: Target::Tree(package.id.clone()),
        });
    }
    for id in app
        .tree
        .roots
        .iter()
        .chain(app.tree.packages.iter().flat_map(|p| p.dependencies.iter()))
    {
        if ids.insert(id.clone()) {
            items.push(Item {
                title: id.clone(),
                subtitle: lang.tr("Not in lockfile", "Нет в lock-файле").into(),
                aliases: vec!["tree node missing дерево узел отсутствует".into()],
                category: Category::Tree,
                target: Target::Tree(id.clone()),
            });
        }
    }
    for (index, spec) in app.tree.in_place_specs.iter().enumerate() {
        items.push(Item {
            title: spec.address.clone(),
            subtitle: format!("{}:{}", spec.file, spec.line),
            aliases: vec![
                "tree in-place spec specification дерево встроенная спецификация".into(),
                spec.file.clone(),
            ],
            category: Category::Tree,
            target: Target::Tree(TreeApp::search_spec_key(index)),
        });
    }
}

pub(super) fn select(app: &mut WorkspaceApp, screen: Screen, target: Target) -> bool {
    match (screen, target) {
        (Screen::Network, Target::Telegram { account, repo }) => app
            .tg
            .select_search_target(account.as_deref(), repo.as_deref()),
        (Screen::Network, Target::Torrent { info_hash }) => app.tg.select_torrent(&info_hash),
        (Screen::Tree, Target::Tree(key)) => app
            .tree
            .as_mut()
            .is_some_and(|t| t.select_search_target(&key)),
        (Screen::Contribute, Target::Contrib { area, package }) => {
            app.contrib.focus(&area, package.as_deref())
        }
        (Screen::Repos, Target::Repo { repo, scope }) => app.repos.jump_repo(&repo, &scope),
        (
            Screen::Repos,
            Target::Package {
                repo,
                scope,
                coordinate,
            },
        ) => app.repos.jump_package(&repo, &scope, &coordinate),
        (Screen::Settings, Target::Setting { page, key }) => {
            if app.settings.is_none() && super::settings_screen::activate(app).is_err() {
                return false;
            }
            app.settings
                .as_mut()
                .is_some_and(|s| s.select_search_target(&page, key.as_deref()))
        }
        _ => false,
    }
}

pub(super) fn select_root(tree: &mut TreeApp) -> bool {
    tree.select_project_root()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::settings::build_schema;
    use vibe_settings::{loader::LayeredRaw, resolver::resolve};

    fn settings() -> PrefsApp {
        let schema = build_schema();
        let prefs = resolve(
            LayeredRaw::default(),
            &schema,
            toml::Table::new(),
            toml::Table::new(),
        );
        PrefsApp::new(prefs, schema, PrefsCtx::new(false))
    }

    #[test]
    fn settings_index_is_bilingual_and_does_not_open_or_edit_forms() {
        let app = settings();
        let mut items = Vec::new();
        settings_items(&app, UiLang::Ru, &mut items);
        assert!(app.form.is_none() && app.open_page.is_none());
        assert!(!app.has_unsaved_changes());
        for (page, en, ru) in [
            (PAGE_KEYBOARD_SHORTCUTS, "Shortcuts", "Сочетания клавиш"),
            (PAGE_KEYBOARD_SHORTCUTS, "hotkeys", "keymap"),
            (
                PAGE_KEYBOARD_TERMINAL_KEYS,
                "Terminal keys",
                "Клавиши терминала",
            ),
            (
                PAGE_KEYBOARD_TERMINAL_KEYS,
                "Keyboard & Terminal Keys",
                "keyboard layout",
            ),
            ("vibe.prefs.appearance.palette", "Palette", "Палитра"),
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
        ] {
            let item = items
                .iter()
                .find(|i| matches!(&i.target, Target::Setting { page: p, key: None } if p == page))
                .unwrap();
            assert!(item.aliases.iter().any(|a| a == en));
            assert!(item.aliases.iter().any(|a| a == ru));
        }
        assert!(items.iter().any(|i| matches!(&i.target, Target::Setting { key: Some(k), .. } if k == "vibe.tree.palette")));
        assert_eq!(
            safe_value(&app, "vibe.tree.palette").as_deref(),
            Some("misanthropic-dark")
        );
        assert!(safe_value(&app, "arbitrary.secret").is_none());
    }
}
