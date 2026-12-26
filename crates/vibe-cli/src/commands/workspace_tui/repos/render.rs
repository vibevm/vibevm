#![deny(unsafe_code)]
use super::{actions::ActionKind, surface::*};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use ratatui_widgets::paragraph::Paragraph;

use super::{Packages, Pane, ReposState, menu, modal, safe};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Theme, Tier},
        ui::{
            hit_map::{HitMap, HitTarget},
            system::wrap,
        },
    },
    workspace_tui::tui_store::repositories::{SortColumn, SortDirection},
};

#[cfg(test)]
pub(super) fn draw(
    state: &mut ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    draw_with_hits(state, area, buf, theme, lang, &mut HitMap::default());
}

pub(super) fn draw_with_hits(
    state: &mut ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    let mono = theme.tier() == Tier::T0;
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    let body = state.forge.paint(body, buf, theme, lang);
    let [left, right] = if body.width < 80 {
        Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(body)
    } else {
        Layout::horizontal([Constraint::Percentage(36), Constraint::Percentage(64)]).areas(body)
    };
    let left_inner = Panel::paint(
        left,
        lang.tr("Repositories", "Репозитории"),
        state.pane == Pane::Repos,
        theme,
        buf,
    );
    hits.push(left, HitTarget::Pane(0));
    let repos = state.visible_repos();
    let rows = repos.iter().map(|index| {
        let repo = &state.repos[*index];
        vec![
            (
                if repo.enabled {
                    if mono { "*" } else { "●" }
                } else if mono {
                    "o"
                } else {
                    "○"
                }
                .into(),
                if repo.enabled {
                    theme.status_ok()
                } else {
                    theme.context_muted()
                },
            ),
            (scope(&repo.badges(), lang), theme.ref_badge()),
            (safe(&repo.name), theme.text()),
            (safe(&repo.channel_or_source), theme.context_muted()),
        ]
    });
    let columns = [
        col("on", lang.tr("On", "Вкл"), 3, 0, Some(2)),
        col("kind", lang.tr("Kind", "Тип"), 16, 0, Some(1)),
        col("repo", lang.tr("Repository", "Репозиторий"), 10, 2, None),
        col("source", lang.tr("Source", "Источник"), 12, 1, Some(0)),
    ];
    let list = Grid {
        pane: 0,
        focused: state.pane == Pane::Repos,
        selected: state.repo_selection,
        columns: &columns,
    }
    .paint(left_inner, rows, theme, buf, hits);
    if repos.is_empty() {
        let create = state.menu_label(ActionKind::CreateSpot);
        let add = state.menu_label(ActionKind::Add);
        let label = format!(
            "[{create}] {} Spot / [{add}] {}",
            lang.tr("Create", "Создать"),
            lang.tr("Add", "Добавить")
        );
        EmptyState::paint(
            list,
            lang.tr("No repositories", "Нет репозиториев"),
            Some(&label),
            theme,
            buf,
        );
    }
    if state.repo_error && left_inner.height > 0 {
        Paragraph::new(Line::styled(
            lang.tr(
                "Could not load repositories",
                "Не удалось загрузить репозитории",
            ),
            theme.warning(),
        ))
        .render(
            Rect::new(left_inner.x, left_inner.bottom() - 1, left_inner.width, 1),
            buf,
        );
    }
    draw_packages(state, right, buf, theme, lang, hits);
    let filter = if state.searching || !state.filter.is_empty() {
        format!("{}{}", state.shortcut("filter", "/"), safe(&state.filter))
    } else {
        state.sort_label(lang, mono)
    };
    clear(footer, buf, theme.panel());
    if footer.height > 1 {
        buf.set_string(
            footer.x,
            footer.y,
            wrap::truncate_tail(&filter, footer.width.into(), theme.tier()),
            theme.context_primary(),
        );
    }
    if footer.height > 0 {
        let keys = [
            state.shortcut("open", "Enter"),
            state.shortcut("share", "s"),
            state.shortcut("menu", "a/F2"),
            state.menu_label(ActionKind::Publish),
            state.menu_label(ActionKind::Install),
            state.shortcut("filter", "/"),
            state.keys.label("core", "search", "F1"),
            state.keys.label("core", "shortcuts", "?"),
        ];
        let labels = [
            lang.tr("Card", "Карточка"),
            lang.tr("Share", "Ссылка"),
            lang.tr("Actions", "Действия"),
            lang.tr("Publish", "Публикация"),
            lang.tr("Install", "Установка"),
            lang.tr("Filter", "Фильтр"),
            lang.tr("Search", "Поиск"),
            lang.tr("Help", "Справка"),
        ];
        let mut hints: Vec<_> = keys
            .iter()
            .zip(labels)
            .enumerate()
            .map(|(i, (key, label))| {
                let mut h = hint(key, label);
                h.is_help = i == 7;
                h.priority = key
                    .strip_prefix("F")
                    .and_then(|n| n.parse::<u8>().ok())
                    .unwrap_or_default();
                h
            })
            .collect();
        if state.searching {
            hints = vec![
                hint("Enter", lang.tr("Apply", "Применить")),
                hint("Esc", lang.tr("Cancel", "Отмена")),
            ];
        }
        HintBar::paint(
            Rect {
                y: footer.bottom() - 1,
                height: 1,
                ..footer
            },
            &hints,
            false,
            theme,
            buf,
        );
    }
    if state.profile.active() {
        hits.block(area);
        modal::draw(state, area, buf, theme, lang, hits);
        if state.profile.repo_detail
            && state.profile.share.is_none()
            && state.form.is_none()
            && state.menu_selection.is_none()
            && state.preparation.is_none()
        {
            for (rect, key) in state.repo_card_buttons(area, lang) {
                hits.push(rect, HitTarget::Key(key.code, key.modifiers));
            }
        }
    }
    if state.menu_selection.is_some() {
        hits.block(area);
        menu::draw_with_hits(state, area, buf, theme, lang, hits);
    }
    let raw = state
        .selected_repo()
        .is_some_and(|r| r.kind == super::data::RepoKind::SpotRaw);
    if let Some(form) = &mut state.form {
        hits.block(area);
        form.draw_with_hits(area, buf, theme, lang, &state.preview.view, raw, hits);
    }
}

fn draw_packages(
    state: &ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    let inner = Panel::paint(
        area,
        lang.tr("Packages", "Пакеты"),
        state.pane == Pane::Packages,
        theme,
        buf,
    );
    hits.push(area, HitTarget::Pane(1));
    let Some(repo) = state.selected_repo() else {
        return;
    };
    let [summary, table] =
        Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
    if summary.height > 0 {
        Paragraph::new(Line::from(vec![
            Span::styled(
                safe(&repo.name),
                theme
                    .text()
                    .add_modifier(ratatui_core::style::Modifier::BOLD),
            ),
            Span::styled(
                format!("  [{}]", scope(repo.kind.badge(), lang)),
                theme.ref_badge(),
            ),
            Span::styled(format!("  {}", safe(&repo.channel_or_source)), theme.dim()),
        ]))
        .render(Rect::new(summary.x, summary.y, summary.width, 1), buf);
    }
    if summary.height > 1 {
        let label = format!(
            "{} · {}{}",
            if repo.enabled {
                lang.tr("Enabled", "Включён")
            } else {
                lang.tr("Disabled", "Выключен")
            },
            packages(state.visible_packages().len(), lang),
            if state.offline {
                lang.tr(" · OFFLINE", " · АВТОНОМНО")
            } else {
                ""
            }
        );
        buf.set_string(
            summary.x,
            summary.y + 1,
            wrap::truncate_tail(&label, summary.width.into(), theme.tier()),
            if repo.enabled {
                theme.status_ok()
            } else {
                theme.context_muted()
            },
        );
    }
    match state.packages.get(&repo.name) {
        Some(Packages::Loading) | None => {
            EmptyState::paint(table, lang.tr("Loading…", "Загрузка…"), None, theme, buf)
        }
        Some(Packages::Error) => EmptyState::paint(
            table,
            lang.tr("Unable to load packages", "Не удалось загрузить пакеты"),
            Some(lang.tr("Offline or unavailable", "Нет сети или доступа")),
            theme,
            buf,
        ),
        Some(Packages::Ready(_)) => {
            let packages = state.visible_packages();
            let sorted = |column, title: &str| {
                let mark = if state.ui_preferences.sort_column != column {
                    ""
                } else {
                    match (state.ui_preferences.sort_direction, theme.tier()) {
                        (SortDirection::Asc, Tier::T0) => " ^",
                        (SortDirection::Desc, Tier::T0) => " v",
                        (SortDirection::Asc, _) => " ▲",
                        _ => " ▼",
                    }
                };
                format!("{title}{mark}")
            };
            let columns = [
                col(
                    "name",
                    &sorted(SortColumn::Name, lang.tr("Package", "Пакет")),
                    10,
                    2,
                    None,
                ),
                col(
                    "version",
                    &sorted(SortColumn::Version, lang.tr("Version", "Версия")),
                    10,
                    0,
                    Some(2),
                ),
                col(
                    "kind",
                    &sorted(SortColumn::Kind, lang.tr("Kind", "Тип")),
                    9,
                    0,
                    Some(1),
                ),
                col("desc", lang.tr("Description", "Описание"), 16, 2, Some(0)),
            ];
            let rows = packages.iter().map(|p| {
                vec![
                    (
                        format!(
                            "{}{}/{}",
                            state
                                .local_marker(repo, p, theme)
                                .unwrap_or_default()
                                .content,
                            safe(&p.group),
                            safe(&p.name)
                        ),
                        theme.text(),
                    ),
                    (safe(&p.version), theme.ref_badge()),
                    (scope(&p.kind, lang), theme.ref_badge()),
                    (safe(&p.description), theme.context_muted()),
                ]
            });
            let list = Grid {
                pane: 1,
                focused: state.pane == Pane::Packages,
                selected: state.package_selection,
                columns: &columns,
            }
            .paint(table, rows, theme, buf, hits);
            if packages.is_empty() {
                let label = format!(
                    "[{}] {}",
                    state.menu_label(ActionKind::Publish),
                    ActionKind::Publish.label(lang)
                );
                EmptyState::paint(
                    list,
                    lang.tr("No packages", "Нет пакетов"),
                    Some(&label),
                    theme,
                    buf,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    #[test]
    fn narrow_wide_bilingual_tables_record_painted_rows_and_sort_headers() {
        for (width, height) in [(80, 24), (160, 40)] {
            for lang in [UiLang::En, UiLang::Ru] {
                for palette in [
                    PaletteName::MisanthropicDark,
                    PaletteName::MisanthropicLight,
                ] {
                    let mut state = super::super::profile_nav_fixture(true);
                    state.pane = Pane::Packages;
                    let area = Rect::new(0, 0, width, height);
                    let theme = Theme::new(palette, Tier::T3);
                    let mut buf = Buffer::empty(area);
                    let mut hits = HitMap::default();
                    draw_with_hits(&mut state, area, &mut buf, &theme, lang, &mut hits);
                    let mut packages = 0;
                    let mut headers = 0;
                    for y in 0..height {
                        for x in 0..width {
                            match hits.hit(x, y) {
                                Some(HitTarget::Row { pane: 1, index }) => {
                                    assert_eq!(index, 0);
                                    assert_eq!(buf[(x, y)].bg, theme.cursor_active().bg.unwrap());
                                    packages += 1;
                                }
                                Some(HitTarget::Key(
                                    KeyCode::Char('n' | 'v' | 'k'),
                                    KeyModifiers::ALT,
                                )) => {
                                    headers += 1;
                                }
                                _ => {}
                            }
                        }
                    }
                    assert!(packages > 0);
                    assert!(headers > 0);
                    assert!(!state.repo_loading);
                    assert!(
                        buf.content
                            .iter()
                            .all(|cell| cell.bg == theme.panel().bg.unwrap()
                                || cell.bg == theme.cursor_inactive().bg.unwrap()
                                || cell.bg == theme.cursor_active().bg.unwrap())
                    );
                }
            }
        }
    }

    #[test]
    fn hints_fit_whole_and_t0_preserves_cyrillic() {
        for width in [64, 80, 120] {
            for lang in [UiLang::En, UiLang::Ru] {
                for tier in [Tier::T0, Tier::T3] {
                    let mut state = super::super::profile_nav_fixture(false);
                    let area = Rect::new(0, 0, width, 26);
                    let mut buf = Buffer::empty(area);
                    let theme = Theme::new(PaletteName::MisanthropicDark, tier);
                    state.draw(area, &mut buf, &theme, lang);
                    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
                    let last: String = (0..width).map(|x| buf[(x, 25)].symbol()).collect();
                    let sep = if tier == Tier::T0 { " | " } else { " · " };
                    let help = lang.tr("?: Help", "?: справка");
                    let actions = last.strip_suffix(help).expect("right-aligned help");
                    assert!(actions.ends_with("   "), "{last}");
                    for entry in actions.trim_end().split(sep) {
                        assert!(
                            [
                                lang.tr("Enter: Card", "Enter: карточка"),
                                lang.tr("s: Share", "s: ссылка"),
                                lang.tr("a/F2: Actions", "a/F2: действия"),
                                lang.tr("p: Publish", "p: публикация"),
                                lang.tr("I: Install", "I: установка"),
                                lang.tr("/: Filter", "/: фильтр"),
                                lang.tr("F1: Search", "F1: поиск"),
                            ]
                            .contains(&entry),
                            "{entry}"
                        );
                    }
                    assert!(text.contains(lang.tr("1 package", "1 пакет")));
                    assert!(text.contains(lang.tr("local", "локальный")));
                    assert!(
                        text.contains(lang.tr(
                            "sort: name asc",
                            if tier == Tier::T0 {
                                "сорт.: имя ^"
                            } else {
                                "сорт.: имя ↑"
                            }
                        )),
                        "{text}"
                    );
                    if tier == Tier::T0 {
                        assert!(
                            text.chars().all(|c| c.is_ascii()
                                || ('А'..='я').contains(&c)
                                || matches!(c, 'ё' | 'Ё')),
                            "{text}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn informational_profile_blocks_all_background_rows() {
        let mut state = super::super::profile_nav_fixture(false);
        state.profile.repo_detail = true;
        let area = Rect::new(0, 0, 80, 24);
        let mut buf = Buffer::empty(area);
        let mut hits = HitMap::default();
        draw_with_hits(
            &mut state,
            area,
            &mut buf,
            &Theme::default(),
            UiLang::En,
            &mut hits,
        );
        assert!(!matches!(hits.hit(2, 4), Some(HitTarget::Row { .. })));
    }
}
