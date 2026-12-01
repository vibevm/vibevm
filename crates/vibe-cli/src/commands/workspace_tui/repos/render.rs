use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};

use super::{Packages, Pane, ReposState, menu, modal, safe};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};

pub(super) fn draw(state: &ReposState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(2)]).areas(area);
    let [left, right] = if body.width < 80 {
        Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(body)
    } else {
        Layout::horizontal([Constraint::Percentage(36), Constraint::Percentage(64)]).areas(body)
    };
    let left_block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Repositories ", " Репозитории "))
        .border_style(if state.pane == Pane::Repos {
            theme.accent()
        } else {
            theme.border()
        });
    let left_inner = left_block.inner(left);
    left_block.render(left, buf);
    let repos = state.visible_repos();
    let height = usize::from(left_inner.height);
    let start = state
        .repo_selection
        .saturating_sub(height.saturating_sub(1));
    let mut lines = Vec::new();
    for (pos, index) in repos.iter().enumerate().skip(start).take(height) {
        let repo = &state.repos[*index];
        let text = format!(
            "{} {} {}  {}",
            if repo.enabled { "●" } else { "○" },
            repo.kind.badge(),
            safe(&repo.name),
            safe(&repo.channel_or_source)
        );
        lines.push(Line::styled(
            text,
            if pos == state.repo_selection {
                theme.row_selection()
            } else {
                theme.text()
            },
        ));
    }
    if state.repo_error {
        lines.push(Line::styled(
            lang.tr(
                "Could not load repositories",
                "Не удалось загрузить репозитории",
            ),
            theme.warning(),
        ));
    }
    Paragraph::new(lines).render(left_inner, buf);

    let right_block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Packages ", " Пакеты "))
        .border_style(if state.pane == Pane::Packages {
            theme.accent()
        } else {
            theme.border()
        });
    let inner = right_block.inner(right);
    right_block.render(right, buf);
    let mut lines = Vec::new();
    if let Some(repo) = state.selected_repo() {
        let rows = state.visible_packages();
        lines.push(Line::styled(
            format!(
                "{}  {}  {}  {}  ({})",
                safe(&repo.name),
                repo.kind.badge(),
                if repo.enabled {
                    lang.tr("enabled", "включён")
                } else {
                    lang.tr("disabled", "выключен")
                },
                safe(&repo.channel_or_source),
                rows.len()
            ),
            theme.title(),
        ));
        lines.push(Line::styled(
            lang.tr(
                "Package  Version  Kind  Description",
                "Пакет  Версия  Тип  Описание",
            ),
            theme.header(),
        ));
        match state.packages.get(&repo.name) {
            Some(Packages::Loading) | None => {
                lines.push(Line::raw(lang.tr("Loading…", "Загрузка…")))
            }
            Some(Packages::Error) => lines.push(Line::styled(
                lang.tr(
                    "Unable to load packages (offline or unavailable)",
                    "Не удалось загрузить пакеты (нет сети или доступа)",
                ),
                theme.warning(),
            )),
            Some(Packages::Ready(_)) => {
                let height = usize::from(inner.height.saturating_sub(2));
                let start = state
                    .package_selection
                    .saturating_sub(height.saturating_sub(1));
                for (pos, p) in rows.iter().enumerate().skip(start).take(height) {
                    lines.push(Line::styled(
                        format!(
                            "{}/{}  {}  {}  {}",
                            safe(&p.group),
                            safe(&p.name),
                            safe(&p.version),
                            safe(&p.kind),
                            safe(&p.description)
                        ),
                        if pos == state.package_selection {
                            theme.row_selection()
                        } else {
                            theme.text()
                        },
                    ));
                }
            }
        }
    }
    Paragraph::new(lines).render(inner, buf);
    let filter = if state.searching || !state.filter.is_empty() {
        format!("/{}", safe(&state.filter))
    } else {
        String::new()
    };
    Paragraph::new(vec![Line::from(Span::styled(filter, theme.accent())), Line::styled(lang.tr("a/F2 actions · c create · + add · p publish · I install · / filter · q quit", "a/F2 действия · c создать · + добавить · p публикация · I установка · / поиск · q выход"), theme.dim())]).render(footer, buf);
    if state.detail {
        modal::draw(state, area, buf, theme, lang);
    }
    if state.menu_selection.is_some() {
        menu::draw(state, area, buf, theme, lang);
    }
    if let Some(form) = &state.form {
        form.draw(
            area,
            buf,
            theme,
            lang,
            &state.preview.view,
            state
                .selected_repo()
                .is_some_and(|r| r.kind == super::data::RepoKind::SpotRaw),
        );
    }
}
