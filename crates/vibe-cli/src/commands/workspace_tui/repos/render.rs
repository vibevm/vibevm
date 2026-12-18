use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use ratatui_widgets::{block::Block, borders::BorderType, clear::Clear, paragraph::Paragraph};

use super::{Packages, Pane, ReposState, menu, modal, safe};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme},
        ui::{
            Column, DataTable, EmptyState, StatusPill, StatusState, Width,
            hit_map::{HitMap, HitTarget},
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
    Clear.render(area, buf);
    buf.set_style(area, theme.panel());
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    let [left, right] = if body.width < 80 {
        Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(body)
    } else {
        Layout::horizontal([Constraint::Percentage(36), Constraint::Percentage(64)]).areas(body)
    };
    let left_block = pane(
        lang.tr("Repositories", "Репозитории"),
        state.pane == Pane::Repos,
        theme,
    );
    let left_inner = left_block.inner(left);
    left_block.render(left, buf);
    hits.push(left, HitTarget::Pane(0));
    let repos = state.visible_repos();
    let rows = repos
        .iter()
        .map(|index| {
            let repo = &state.repos[*index];
            vec![
                Line::styled(
                    if repo.enabled { "●" } else { "○" },
                    if repo.enabled {
                        theme.success()
                    } else {
                        theme.dim()
                    },
                ),
                Line::styled(repo.badges(), kind_style(repo.kind.badge(), theme)),
                Line::styled(safe(&repo.name), theme.title()),
                Line::styled(safe(&repo.channel_or_source), theme.dim()),
            ]
        })
        .collect();
    let columns = vec![
        Column::new(lang.tr("On", "Вкл"), Width::Fixed(3)),
        Column::new(lang.tr("Kind", "Тип"), Width::Fixed(16)).visible_at(28),
        Column::new(lang.tr("Repository", "Репозиторий"), Width::Fill(2)),
        Column::new(lang.tr("Source", "Источник"), Width::Fill(1)).visible_at(48),
    ];
    let geometry = DataTable::new(columns, rows)
        .selected(state.repo_selection)
        .render(left_inner, buf, theme);
    for (rect, index) in geometry.rows {
        hits.push(rect, HitTarget::Row { pane: 0, index });
    }
    if repos.is_empty() {
        EmptyState::new(
            lang.tr("No repositories", "Нет репозиториев"),
            lang.tr(
                "Press [c] to create a Spot repo or [+] to add one",
                "[c] создать Spot или [+] добавить",
            ),
        )
        .render(geometry.body, buf, theme);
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
        state.sort_label()
    };
    Paragraph::new(vec![Line::from(Span::styled(filter, theme.accent())),
        Line::from(vec![Span::styled("F1 ", theme.key()), Span::styled(state.legend(lang.tr("Search · Enter Card · s Share · a/F2 Actions · p Publish · I Install · / Filter · ? Help", "Поиск · Enter Карточка · s Ссылка · a/F2 Действия · p Публикация · I Установка · / Фильтр · ? Справка")), theme.dim())])]).render(footer, buf);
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

fn pane<'a>(title: &'a str, active: bool, theme: &Theme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .style(theme.panel())
        .title(format!(" {}{title} ", if active { "● " } else { "" }))
        .border_style(if active {
            theme.accent()
        } else {
            theme.border()
        })
}

fn draw_packages(
    state: &ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    let block = pane(
        lang.tr("Packages", "Пакеты"),
        state.pane == Pane::Packages,
        theme,
    );
    let inner = block.inner(area);
    block.render(area, buf);
    hits.push(area, HitTarget::Pane(1));
    let Some(repo) = state.selected_repo() else {
        return;
    };
    let [summary, table] =
        Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);
    if summary.height > 0 {
        Paragraph::new(Line::from(vec![
            Span::styled(safe(&repo.name), theme.title()),
            Span::styled(
                format!("  [{}]", repo.kind.badge()),
                kind_style(repo.kind.badge(), theme),
            ),
            Span::styled(format!("  {}", safe(&repo.channel_or_source)), theme.dim()),
        ]))
        .render(Rect::new(summary.x, summary.y, summary.width, 1), buf);
    }
    if summary.height > 1 {
        let label = format!(
            "{} · {} {}{}",
            if repo.enabled {
                lang.tr("Enabled", "Включён")
            } else {
                lang.tr("Disabled", "Выключен")
            },
            state.visible_packages().len(),
            lang.tr("packages", "пакетов"),
            if state.offline {
                lang.tr(" · OFFLINE", " · АВТОНОМНО")
            } else {
                ""
            }
        );
        StatusPill::new(
            label,
            if repo.enabled {
                StatusState::Active
            } else {
                StatusState::Inactive
            },
        )
        .render(
            Rect::new(summary.x, summary.y + 1, summary.width, 1),
            buf,
            theme,
        );
    }
    match state.packages.get(&repo.name) {
        Some(Packages::Loading) | None => {
            EmptyState::new(lang.tr("Loading…", "Загрузка…"), "").render(table, buf, theme);
        }
        Some(Packages::Error) => {
            EmptyState::new(
                lang.tr("Unable to load packages", "Не удалось загрузить пакеты"),
                lang.tr("Offline or unavailable", "Нет сети или доступа"),
            )
            .render(table, buf, theme);
        }
        Some(Packages::Ready(_)) => {
            let packages = state.visible_packages();
            let sort = |column| {
                (state.ui_preferences.sort_column == column)
                    .then_some(state.ui_preferences.sort_direction == SortDirection::Asc)
            };
            let columns = vec![
                Column::new(lang.tr("Package", "Пакет"), Width::Fill(2))
                    .sortable(sort(SortColumn::Name)),
                Column::new(lang.tr("Version", "Версия"), Width::Fixed(10))
                    .right()
                    .sortable(sort(SortColumn::Version)),
                Column::new(lang.tr("Kind", "Тип"), Width::Fixed(9))
                    .sortable(sort(SortColumn::Kind)),
                Column::new(lang.tr("Description", "Описание"), Width::Fill(2)).visible_at(56),
            ];
            let rows = packages
                .iter()
                .map(|p| {
                    vec![
                        Line::from(vec![
                            state.local_marker(repo, p, theme).unwrap_or_default(),
                            Span::styled(format!("{}/", safe(&p.group)), theme.dim()),
                            Span::styled(safe(&p.name), theme.title()),
                        ]),
                        Line::styled(safe(&p.version), theme.text().fg(theme.color(Role::Foam))),
                        Line::styled(safe(&p.kind), kind_style(&p.kind, theme)),
                        Line::styled(safe(&p.description), theme.dim()),
                    ]
                })
                .collect();
            let geometry = DataTable::new(columns, rows)
                .selected(state.package_selection)
                .render(table, buf, theme);
            for (rect, index) in geometry.rows {
                hits.push(rect, HitTarget::Row { pane: 1, index });
            }
            for (rect, index) in geometry.headers {
                if let Some(key) = ['n', 'v', 'k'].get(index) {
                    hits.push(rect, HitTarget::Key(KeyCode::Char(*key), KeyModifiers::ALT));
                }
            }
            if packages.is_empty() {
                EmptyState::new(
                    lang.tr("No packages", "Нет пакетов"),
                    lang.tr(
                        "Press [p] to publish a package",
                        "Нажмите [p] для публикации пакета",
                    ),
                )
                .render(geometry.body, buf, theme);
            }
        }
    }
}

fn kind_style(kind: &str, theme: &Theme) -> ratatui_core::style::Style {
    match kind {
        "spot:enc" => theme.warning(),
        "spot:raw" | "spot:plain" => theme.accent(),
        "embedded" | "local" => theme.success(),
        _ => theme.text().fg(theme.color(Role::Foam)),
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
                                    assert_eq!(buf[(x, y)].bg, theme.row_selection().bg.unwrap());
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
                                || cell.bg == theme.row_selection().bg.unwrap())
                    );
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
