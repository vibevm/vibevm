//! Pure rendering for universal search; no provider loading or transport work.
#![deny(unsafe_code)]
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::Widget,
};

use super::super::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            Window,
            modal_frame::ModalAir,
            system::{
                cursor::{CursorState, paint_row_bg},
                empty::EmptyState,
                hint_bar::{HintBar, HintEntry},
                style::SystemStyle,
                table::COL_GAP,
            },
        },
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
    let ink = SystemStyle(theme);
    let outer = Window::popup_rect(
        area,
        area.width.saturating_sub(4).min(108),
        area.height.saturating_sub(2).min(22),
    );
    let inner = Window::paint_popup(
        area,
        buf,
        Line::styled(
            lang.tr(" Search Everywhere ", " Поиск везде "),
            ink.modal_title(false),
        ),
        outer,
        ink.modal_border(false),
        theme,
        true,
    );
    hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
    hits.block(outer);
    let padded = ModalAir::for_inner(inner, inner.height, 0, 32).content_rect(inner);
    let [query, tabs, hint, results, preview] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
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
    Widget::render(Line::styled(button, ink.heading()), shortcut, buf);
    hits.push(shortcut, HitTarget::Key(KeyCode::F(2), KeyModifiers::NONE));
    let n = state.matches.len();
    let count = format!(" {n} {} ", match_label(n, lang));
    let count_width = Line::raw(count.clone()).width() as u16;
    let [input, count_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(count_width)]).areas(query);
    Widget::render(
        Line::from(vec![
            Span::styled("> ", ink.heading()),
            Span::styled(state.query.clone(), theme.text()),
            Span::styled("_", ink.heading()),
        ]),
        input,
        buf,
    );
    Widget::render(Line::styled(count, ink.muted()), count_area, buf);
    draw_tabs(tabs, buf, state, theme, lang, hits);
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
    Widget::render(Line::styled(display(description), ink.muted()), hint, buf);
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
            if !state.query.is_empty() {
                return String::new();
            }
            lang.tr(
                "Type to search across the workspace",
                "Введите запрос для поиска в рабочей области",
            )
            .to_owned()
        });
    Widget::render(
        Line::styled(display(preview_text), ink.subtle()),
        preview,
        buf,
    );
    let hints = [
        ("Enter", lang.tr("Open", "Открыть")),
        ("Esc", lang.tr("Close", "Закрыть")),
        ("Tab", lang.tr("Scope", "Категория")),
        ("↑/↓", lang.tr("Select", "Выбор")),
    ];
    let mut hints: Vec<_> = hints
        .into_iter()
        .enumerate()
        .map(|(i, (key, label))| HintEntry {
            key,
            label,
            priority: i as u8,
            is_help: false,
        })
        .collect();
    HintBar::gate_submit(
        &mut hints,
        "Enter",
        state
            .selected_item()
            .is_some_and(|item| !item.catalog().is_some_and(|e| e.disabled)),
    );
    let bar = Rect::new(area.x, area.bottom() - 1, area.width, 1);
    hits.block(bar);
    for h in HintBar::paint(bar, &hints, true, theme, buf) {
        let code = match hints[h.original_index].key {
            "Enter" => KeyCode::Enter,
            "Esc" => KeyCode::Esc,
            "Tab" => KeyCode::Tab,
            _ => continue,
        };
        hits.push(
            Rect::new(h.x, bar.y, h.width, 1),
            HitTarget::Key(code, KeyModifiers::NONE),
        );
    }
}

fn draw_tabs(
    area: Rect,
    buf: &mut Buffer,
    state: &SearchState,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    if area.is_empty() || state.tab_idx >= state.tabs.len() {
        return;
    }
    let ink = SystemStyle(theme);
    let (left, right) = if ink.mono() {
        ("<", ">")
    } else {
        ("‹", "›")
    };
    let label = |i: usize| tab_label(state.tabs[i], lang);
    let width = |i| Span::raw(label(i)).width() as u16 + 2;
    // Keep the longest prefix ending at the active tab that leaves room for edge markers.
    let active = state.tab_idx;
    let mut start = active;
    let mut used = width(active) + u16::from(active + 1 < state.tabs.len());
    while start > 0 && used + width(start - 1) + u16::from(start > 1) <= area.width {
        start -= 1;
        used += width(start);
    }
    let mut x = area.x;
    if start > 0 {
        buf.set_string(x, area.y, left, ink.heading());
        x += 1;
    }
    for i in start..state.tabs.len() {
        let w = width(i);
        if x + w + u16::from(i + 1 < state.tabs.len()) > area.right() {
            buf.set_string(area.right() - 1, area.y, right, ink.heading());
            break;
        }
        let rect = Rect::new(x, area.y, w, 1);
        let style = if i == active {
            ink.active()
        } else {
            ink.subtle()
        };
        buf.set_style(rect, style);
        buf.set_string(x + 1, area.y, label(i), style);
        hits.push(rect, HitTarget::SearchTab(i));
        x += w;
    }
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
        EmptyState::paint(
            area,
            lang.tr("No matches", "Совпадений нет"),
            None,
            theme,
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
    _checkouts: &super::search_worktrees::CheckoutIndex,
    theme: &Theme,
    lang: UiLang,
) {
    let ink = SystemStyle(theme);
    let (area, base) = if selected {
        (
            paint_row_bg(area, CursorState::Active, theme, buf),
            ink.active(),
        )
    } else if hit.item.catalog().is_some_and(|e| e.disabled) {
        (area, ink.muted())
    } else {
        (area, ink.text())
    };
    let inset = u16::from(!(selected && ink.mono()));
    let area = Rect::new(
        area.x + inset,
        area.y,
        area.width.saturating_sub(inset + 1),
        1,
    );
    // Keep the badge and title in one ink run; a per-cell reset is costly on open.
    let title_style = base.add_modifier(Modifier::BOLD);
    const BADGE_WIDTH: usize = Category::Contrib.badge().len();
    let badge = format!(" {:<BADGE_WIDTH$} ", hit.item.category.badge());
    let [badge_area, title_area] = Layout::horizontal([
        Constraint::Length(badge.len() as u16 + 1),
        Constraint::Min(0),
    ])
    .areas(area);
    Widget::render(Line::styled(badge, title_style), badge_area, buf);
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
    let secondary = secondary.replace(" · ", "  ·  ").replace(" | ", "  |  ");
    let secondary_width = (Span::raw(&secondary).width() as u16).min(title_area.width / 2);
    let [title, _, subtitle] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(if secondary.is_empty() { 0 } else { COL_GAP }),
        Constraint::Length(secondary_width),
    ])
    .areas(title_area);
    let highlight = title_style.add_modifier(Modifier::UNDERLINED);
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
        Line::styled(secondary, if selected { base } else { ink.muted() }),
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
use crate::commands::tree::tui::theme::Role;
#[cfg(test)]
#[path = "search_render_tests.rs"]
mod tests;

#[cfg(test)]
mod viewport_tests {
    use super::super::search_everywhere::Item;
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    #[test]
    fn complete_active_tabs_and_original_click_indices() {
        let mut state = SearchState::default();
        state.open(Screen::Files, true, vec![]);
        assert!(state.tabs.len() > 5);
        for lang in [UiLang::En, UiLang::Ru] {
            for tier in [Tier::T0, Tier::T3] {
                let theme = Theme::new(PaletteName::MisanthropicDark, tier);
                for w in [120, 80, 64] {
                    for active in 0..state.tabs.len() {
                        state.mouse_tab(active);
                        let a = Rect::new(0, 0, w, 24);
                        let mut buf = Buffer::empty(a);
                        let mut hits = HitMap::default();
                        draw_with_hits(a, &mut buf, &state, &theme, lang, &mut hits);
                        let mut visible = vec![];
                        for y in 0..24 {
                            for x in 0..w {
                                if let Some(HitTarget::SearchTab(i)) = hits.hit(x, y) {
                                    visible.push((x, y, i.to_owned()));
                                }
                            }
                        }
                        assert!(visible.iter().any(|v| v.2 == active));
                        for group in visible.chunk_by(|a, b| a.2 == b.2) {
                            let label: String = group
                                .iter()
                                .map(|&(x, y, _)| buf[(x, y)].symbol())
                                .collect();
                            assert_eq!(
                                label,
                                format!(" {} ", tab_label(state.tabs[group[0].2], lang))
                            );
                        }
                        let &(x, y, index) = visible.last().unwrap();
                        let Some(HitTarget::SearchTab(clicked)) = hits.hit(x, y) else {
                            panic!()
                        };
                        state.mouse_tab(clicked.to_owned());
                        assert_eq!(state.tab_idx, index);
                        let line: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
                        assert_eq!(
                            line.contains(if tier == Tier::T0 { "<" } else { "‹" }),
                            visible[0].2 > 0
                        );
                        assert_eq!(
                            line.contains(if tier == Tier::T0 { ">" } else { "›" }),
                            index + 1 < state.tabs.len()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn long_titles_leave_two_spaces_before_shortcuts_and_context() {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let mut s = SearchState::default();
        s.open(
            Screen::Files,
            true,
            vec![Item {
                title: "Я".repeat(130),
                subtitle: "Alt+Backspace · Files".into(),
                category: Category::Dir,
                target: Target::Dir { path: ".".into() },
                aliases: vec![],
            }],
        );
        for w in [120, 80, 64] {
            let a = Rect::new(0, 0, w, 24);
            let mut buf = Buffer::empty(a);
            draw(a, &mut buf, &s, &theme, UiLang::Ru);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("Я  Alt+Backspace  ·  Files"), "{text}");
        }
    }
}
