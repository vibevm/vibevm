//! Pure rendering for universal search; no provider loading or transport work.
#![deny(unsafe_code)]
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Widget,
};

use super::super::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme},
        ui::{Window, active_selection},
    },
};
use super::{
    Screen,
    search_everywhere::{Category, Match, SearchState, Target},
};

use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
#[cfg(test)]
pub(crate) fn draw(area: Rect, buf: &mut Buffer, state: &SearchState, theme: &Theme, lang: UiLang) {
    draw_with_hits(area, buf, state, theme, lang, &mut HitMap::default());
}
pub(super) fn draw_with_hits(
    area: Rect,
    buf: &mut Buffer,
    state: &SearchState,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    if !state.is_open() || area.width < 8 || area.height < 6 {
        return;
    }
    let width = area.width.saturating_sub(4).clamp(68, 108).min(area.width);
    let height = area.height.saturating_sub(2).clamp(16, 26).min(area.height);
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Search Everywhere ", " Поиск везде "),
            theme.title(),
        ),
        width,
        height,
        theme,
    );
    // Keep blank gutters in the border's foreground run. All content supplies
    // its own ink; the raised modal background stays intact.
    buf.set_style(inner, theme.border());
    hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
    hits.block(Rect::new(
        inner.x.saturating_sub(1),
        inner.y.saturating_sub(1),
        inner.width.saturating_add(2),
        inner.height.saturating_add(2),
    ));
    let padded = Rect::new(
        inner.x + 1,
        inner.y,
        inner.width.saturating_sub(2),
        inner.height,
    );
    let [query, tabs, hint, results, preview, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(padded);
    let ascii = theme.tier() == crate::commands::tree::tui::theme::Tier::T0;
    let display = |s: String| if ascii { s.replace('·', "|") } else { s };
    let button = display(lang.tr("[Shortcuts · F2]", "[Клавиши · F2]").into());
    let [query, shortcut] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(Line::raw(&button).width() as u16),
    ])
    .areas(query);
    Widget::render(Line::styled(button, theme.accent()), shortcut, buf);
    hits.push(shortcut, HitTarget::Key(KeyCode::F(2), KeyModifiers::NONE));
    let n = state.matches.len();
    let count = format!(" {n} {} ", match_label(n, lang));
    let count_width = Line::raw(count.clone()).width() as u16;
    let [input, count_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(count_width)]).areas(query);
    Widget::render(
        Line::from(vec![
            Span::styled("> ", theme.accent()),
            Span::styled(state.query.clone(), theme.text()),
            Span::styled("_", theme.accent()),
        ]),
        input,
        buf,
    );
    Widget::render(Line::styled(count, theme.selection()), count_area, buf);
    let spans: Vec<_> = state
        .tabs
        .iter()
        .enumerate()
        .map(|(index, category)| {
            Span::styled(
                format!(" {} ", tab_label(*category, lang)),
                if index == state.tab_idx {
                    active_selection(theme)
                } else {
                    theme.dim()
                },
            )
        })
        .collect();
    let mut x = tabs.x;
    for (index, span) in spans.iter().enumerate() {
        let w = (span.width() as u16).min(tabs.right().saturating_sub(x));
        hits.push(
            Rect::new(x, tabs.y, w, tabs.height),
            HitTarget::SearchTab(index),
        );
        x += w;
    }
    Widget::render(Line::from(spans), tabs, buf);
    let context = screen_label(state.context, lang);
    let description = if state.tab_idx == 0 {
        format!(
            "{} {context}",
            lang.tr(
                "Searching everywhere · boosting",
                "Поиск везде · приоритет:"
            )
        )
    } else {
        lang.tr("Searching selected category", "Поиск в выбранной категории")
            .to_owned()
    };
    Widget::render(Line::styled(display(description), theme.dim()), hint, buf);
    draw_results(
        Rect::new(inner.x, results.y, inner.width, results.height),
        buf,
        state,
        theme,
        lang,
        hits,
    );
    let preview_text = state
        .selected_item()
        .map(|item| {
            if let Some(e) = item.catalog() {
                if e.disabled {
                    return e.note.clone();
                }
                if e.group == 2 {
                    return lang
                        .tr(
                            "Enter: switch screen only",
                            "Enter: только переход к экрану",
                        )
                        .into();
                }
                if !e.note.is_empty() {
                    return e.note.clone();
                }
            }
            target_hint(&item.target, lang)
        })
        .unwrap_or_else(|| {
            lang.tr(
                "Type to search across the workspace",
                "Введите запрос для поиска в рабочей области",
            )
            .to_owned()
        });
    Widget::render(
        Line::styled(display(preview_text), theme.accent()),
        preview,
        buf,
    );
    Widget::render(
        Line::styled(
            if theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                lang.tr(
                    "Up/Dn select | Tab scope | Enter open | Esc close",
                    "Up/Dn выбор | Tab категория | Enter открыть | Esc закрыть",
                )
            } else {
                lang.tr(
                    "↑/↓ select · Tab scope · Enter open · Esc close",
                    "↑/↓ выбор · Tab категория · Enter открыть · Esc закрыть",
                )
            },
            theme.dim(),
        ),
        keys,
        buf,
    );
}

fn match_label(n: usize, lang: UiLang) -> &'static str {
    let ru = match (n % 10, n % 100) {
        (_, 11..=14) => "совпадений",
        (1, _) => "совпадение",
        (2..=4, _) => "совпадения",
        _ => "совпадений",
    };
    lang.tr(if n == 1 { "match" } else { "matches" }, ru)
}

fn tab_label(category: Option<Category>, lang: UiLang) -> &'static str {
    match category {
        None => lang.tr("All", "Все"),
        Some(Category::Worktree) => lang.tr("Worktrees", "Деревья Git"),
        Some(Category::Dir) => lang.tr("Dirs", "Каталоги"),
        Some(Category::Package) => lang.tr("Packages", "Пакеты"),
        Some(Category::Repo) => lang.tr("Repos", "Репозитории"),
        Some(Category::Telegram) => "Telegram",
        Some(Category::Setting) => lang.tr("Settings", "Настройки"),
        Some(Category::Contrib) => lang.tr("Contribute", "Контрибьютор"),
        Some(Category::Tree) => lang.tr("Tree", "Дерево"),
        Some(Category::Action) => lang.tr("Actions", "Действия"),
    }
}

fn screen_label(screen: Screen, lang: UiLang) -> &'static str {
    screen.label(lang, false)
}

fn draw_results(
    area: Rect,
    buf: &mut Buffer,
    state: &SearchState,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    if area.height == 0 {
        return;
    }
    if state.matches.is_empty() {
        Widget::render(
            Line::styled(lang.tr("No matches", "Совпадений нет"), theme.dim()),
            area,
            buf,
        );
        return;
    }
    let start = state
        .selected
        .saturating_sub(area.height.saturating_sub(1) as usize);
    for (offset, hit) in state
        .matches
        .iter()
        .skip(start)
        .take(area.height as usize)
        .enumerate()
    {
        let rect = Rect::new(area.x, area.y + offset as u16, area.width, 1);
        hits.push(
            rect,
            HitTarget::Row {
                pane: 30,
                index: start + offset,
            },
        );
        draw_hit(
            rect,
            buf,
            hit,
            start + offset == state.selected,
            &state.checkouts,
            theme,
            lang,
        );
    }
}

fn draw_hit(
    area: Rect,
    buf: &mut Buffer,
    hit: &Match,
    selected: bool,
    checkouts: &super::search_worktrees::CheckoutIndex,
    theme: &Theme,
    lang: UiLang,
) {
    let base = if selected {
        active_selection(theme)
    } else {
        theme.text()
    };
    let disabled = hit.item.catalog().is_some_and(|e| e.disabled);
    let base = if disabled {
        base.add_modifier(Modifier::DIM)
    } else {
        base
    };
    if selected {
        buf.set_style(area, base);
    } else if disabled {
        buf.set_style(area, Style::new().add_modifier(Modifier::DIM));
    }
    let area = Rect::new(area.x + 1, area.y, area.width.saturating_sub(2), 1);
    let role = match hit.item.category {
        Category::Worktree | Category::Dir | Category::Package => Role::Accent,
        Category::Repo => Role::Rose,
        Category::Telegram => Role::Foam,
        Category::Setting => Role::Gold,
        Category::Tree => Role::Muted,
        Category::Contrib => Role::Foam,
        Category::Action => Role::Gold,
    };
    let badge_style = Style::new()
        .fg(theme.color(Role::Base))
        .bg(theme.color(role))
        .add_modifier(Modifier::BOLD);
    let accent = match &hit.item.target {
        Target::Worktree { path, .. } => checkouts
            .containing(path)
            .map(|c| checkouts.accent(c, theme)),
        _ => None,
    };
    let badge_style = accent.map_or(badge_style, |wt| {
        Style::new()
            .fg(wt.fg.unwrap_or(theme.color(Role::Accent)))
            .bg(theme.color(Role::Surface1))
            .add_modifier(Modifier::BOLD)
    });
    let base = if selected {
        base
    } else {
        accent.map_or(base, |s| base.patch(s))
    };
    const BADGE_WIDTH: usize = Category::Contrib.badge().len();
    let badge = format!(" {:<BADGE_WIDTH$} ", hit.item.category.badge());
    let [badge_area, title_area] = Layout::horizontal([
        Constraint::Length(badge.len() as u16 + 1),
        Constraint::Min(0),
    ])
    .areas(area);
    Widget::render(Line::styled(badge, badge_style), badge_area, buf);
    let secondary = if hit.recent {
        format!("{} · {}", lang.tr("recent", "недавно"), hit.item.subtitle)
    } else {
        hit.item.subtitle.clone()
    };
    let secondary = if theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
        secondary.replace('·', "|")
    } else {
        secondary
    };
    let secondary_width = (Line::raw(secondary.clone()).width() as u16).min(title_area.width / 2);
    let [title, subtitle] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(secondary_width)])
            .areas(title_area);
    // Carry bold ink from the badge through the separator and title padding
    // instead of resetting it on either side of the title.
    let title_style = base.add_modifier(Modifier::BOLD);
    if !selected && !title_area.is_empty() {
        buf.set_style(
            Rect::new(title.x - 1, title.y, title.width + 1, 1),
            title_style,
        );
    }
    let highlight = if selected {
        base.add_modifier(Modifier::UNDERLINED)
    } else {
        theme
            .accent()
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    };
    let line = if hit.highlights.is_empty() {
        Line::styled(hit.item.title.as_str(), title_style)
    } else {
        Line::from_iter(hit.item.title.char_indices().map(|(start, ch)| {
            let matched = hit
                .highlights
                .iter()
                .any(|&(from, to)| from <= start && start < to);
            Span::styled(
                ch.to_string(),
                if matched { highlight } else { title_style },
            )
        }))
    };
    Widget::render(line, title, buf);
    Widget::render(
        Line::styled(secondary, if selected { base } else { theme.dim() }),
        subtitle,
        buf,
    );
}

fn target_hint(target: &Target, lang: UiLang) -> String {
    match target {
        Target::Worktree { .. } => lang
            .tr(
                "Enter: Worktrees · Alt+Enter: project tree",
                "Enter: рабочие деревья · Alt+Enter: дерево проекта",
            )
            .into(),
        Target::Dir { .. } => lang
            .tr(
                "Enter: Files · Alt+Enter: Vibe project",
                "Enter: файлы · Alt+Enter: проект Vibe",
            )
            .into(),
        Target::Package { .. } => lang
            .tr(
                "Enter: open Package Card in [4] Repositories",
                "Enter: открыть карточку пакета в [4] Репозитории",
            )
            .to_owned(),
        Target::Repo { .. } => lang
            .tr(
                "Enter: select repository in [4] Repositories",
                "Enter: выбрать репозиторий в [4] Репозитории",
            )
            .to_owned(),
        Target::Telegram { .. } | Target::Torrent { .. } => lang
            .tr(
                "Enter: open target in [5] Network",
                "Enter: открыть в [5] Сеть",
            )
            .to_owned(),
        Target::Contrib { .. } => lang
            .tr(
                "Enter: open in [6] Contribute",
                "Enter: открыть в [6] Контрибьютор",
            )
            .to_owned(),
        Target::Setting { page, key } => format!(
            "{} {}{}",
            lang.tr("Enter: jump to setting", "Enter: перейти к настройке"),
            page,
            key.as_ref()
                .map(|key| format!(" · {key}"))
                .unwrap_or_default()
        ),
        Target::Tree(_) => lang
            .tr(
                "Enter: select node in [1] Project Tree",
                "Enter: выбрать узел в [1] Дерево проекта",
            )
            .to_owned(),
        Target::Action(_) => lang
            .tr("Enter: run action", "Enter: выполнить действие")
            .to_owned(),
    }
}

#[cfg(test)]
#[path = "search_render_tests.rs"]
mod tests;
