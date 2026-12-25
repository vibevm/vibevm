#![deny(unsafe_code)]
//! Pure rendering for universal search; no provider loading or transport work.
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
        area.height.saturating_sub(2).min(30),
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
    let display = |s: String| {
        if ascii {
            s.replace('·', "|").replace('—', "-")
        } else {
            s
        }
    };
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
    let chips = state.agents.chips();
    let mut query_text = state.query.clone();
    if matches!(
        state.tabs.get(state.tab_idx),
        Some(None | Some(Category::Agents))
    ) && (!chips.hosts.is_empty() || !chips.repos.is_empty())
    {
        query_text = state
            .query
            .split_inclusive(char::is_whitespace)
            .map(|part| {
                let token = part.trim_end();
                if chips.contains(token) {
                    format!("[{token}]{}", &part[token.len()..])
                } else {
                    part.to_owned()
                }
            })
            .collect();
    }
    Widget::render(
        Line::from(vec![
            Span::styled("> ", ink.heading()),
            Span::styled(query_text, theme.text()),
            Span::styled("_", ink.heading()),
        ]),
        input,
        buf,
    );
    Widget::render(Line::styled(count, ink.muted()), count_area, buf);
    draw_tabs(tabs, buf, state, theme, lang, hits);
    let context = screen_label(state.context, lang);
    let description = if state.editor_context
        && (state.tab_idx == 0 || state.tabs.get(state.tab_idx) == Some(&Some(Category::Action)))
    {
        lang.tr(
            "Searching everywhere · editor first",
            "поиск везде · сначала редактор",
        )
        .into()
    } else if state.tab_idx == 0 {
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
                if let Some(cmd) = &e.editor
                    && e.note.is_empty()
                {
                    return cmd.label(ascii, preview.width.into());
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
            if let Some(i) = state.content.menu {
                return [
                    lang.tr("Open", "Открыть"),
                    lang.tr("Enter agent", "Войти в агента"),
                    lang.tr("To Message", "В сообщение"),
                ]
                .iter()
                .enumerate()
                .map(|(n, label)| {
                    if i == n {
                        format!("[{label}]")
                    } else {
                        label.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("  ");
            }
            if matches!(
                item.category,
                Category::Log | Category::Clip | Category::Agents
            ) {
                let actions = match (lang, ascii) {
                    (UiLang::Ru, true) => "Вправо — действия, в сообщение",
                    (UiLang::Ru, false) => "→: действия, в сообщение",
                    (UiLang::En, true) => "Right: actions, to Message",
                    (UiLang::En, false) => "→: actions, to Message",
                };
                return format!("{}  {actions}", super::agents_search::hint(lang));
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
    let arrows = super::agents_bridge::display_text("↑/↓", ascii, lang);
    let hints = [
        ("Enter", lang.tr("Open", "Открыть")),
        ("Esc", lang.tr("Close", "Закрыть")),
        ("Tab", lang.tr("Scope", "Категория")),
        (arrows.as_str(), lang.tr("Select", "Выбор")),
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
        Some(Category::Log) => "LOG",
        Some(Category::Clip) => "CLIP",
        Some(Category::Agents) => lang.tr("Agents", "Агенты"),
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

fn fit_agent_detail(text: String, cap: usize, ascii: bool) -> String {
    if Span::raw(&text).width() <= cap {
        return text;
    }
    let dots = if ascii { "..." } else { "…" };
    let sep = if ascii { "  |  " } else { "  ·  " };
    let mut out = String::new();
    for part in text.split(sep) {
        let next = if out.is_empty() {
            part.to_owned()
        } else {
            format!("{out}{sep}{part}")
        };
        if Span::raw(&next).width() + 1 + dots.chars().count() > cap {
            break;
        }
        out = next;
    }
    if !out.is_empty() {
        out.push(' ');
    }
    out.extend(dots.chars().take(cap));
    out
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
    let editor = hit.item.catalog().and_then(|e| e.editor.as_ref());
    let secondary = if let Some(cmd) = editor {
        let title_width = Span::raw(&hit.item.title).width();
        let limit =
            usize::from(title_area.width).saturating_sub(title_width + usize::from(COL_GAP));
        cmd.label(ink.mono(), limit)
    } else {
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
        secondary.replace(" · ", "  ·  ").replace(" | ", "  |  ")
    };
    let cap = if editor.is_some() {
        title_area.width.saturating_sub(COL_GAP)
    } else {
        title_area.width / 2
    };
    let secondary = if hit.item.category == Category::Agents {
        fit_agent_detail(
            secondary,
            cap.into(),
            theme.tier() == crate::commands::tree::tui::theme::Tier::T0,
        )
    } else {
        secondary
    };
    let secondary_width = Span::raw(&secondary).width().min(usize::from(cap)) as u16;
    let [title, _, subtitle] = Layout::horizontal([
        Constraint::Min(0),
        Constraint::Length(if secondary.is_empty() { 0 } else { COL_GAP }),
        Constraint::Length(secondary_width),
    ])
    .areas(title_area);
    let highlight = title_style.add_modifier(Modifier::UNDERLINED);
    let clipped;
    let label = if hit.item.category == Category::Log {
        clipped = crate::commands::tree::tui::ui::system::wrap::truncate_tail(
            &hit.item.title,
            title.width.into(),
            theme.tier(),
        );
        clipped.as_str()
    } else {
        hit.item.title.as_str()
    };
    let line = if hit.highlights.is_empty() {
        Line::styled(label, title_style)
    } else {
        use unicode_segmentation::UnicodeSegmentation;
        let mut end = 0;
        Line::from_iter(label.graphemes(true).map(|ch| {
            let start = end;
            end += ch.chars().count();
            let matched = hit
                .highlights
                .iter()
                .any(|&(from, to)| from < end && start < to);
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
    let open =
        |screen: Screen, en, ru| format!("Enter: {} {}", lang.tr(en, ru), screen.numbered(lang));
    match target {
        Target::Worktree { .. } => format!(
            "Enter: {} · Alt+Enter: {}",
            Screen::Worktrees.numbered(lang),
            Screen::Tree.numbered(lang)
        ),
        Target::Dir { .. } => format!(
            "Enter: {} · Alt+Enter: {}",
            Screen::Files.numbered(lang),
            lang.tr("Vibe project", "проект Vibe")
        ),
        Target::Package { .. } => open(
            Screen::Repos,
            "open Package Card in",
            "открыть карточку пакета в",
        ),
        Target::Repo { .. } => open(
            Screen::Repos,
            "select repository in",
            "выбрать репозиторий в",
        ),
        Target::Telegram { .. } | Target::Torrent { .. } => {
            open(Screen::Network, "open target in", "открыть в")
        }
        Target::Contrib { .. } => open(Screen::Contribute, "open in", "открыть в"),
        Target::Setting { page, key } => format!(
            "{} · {page}{}",
            open(
                Screen::Settings,
                "jump to setting in",
                "перейти к настройке в"
            ),
            key.as_ref()
                .map(|key| format!(" · {key}"))
                .unwrap_or_default()
        ),
        Target::Tree(_) => open(Screen::Tree, "select node in", "выбрать узел в"),
        Target::Agent(_) => super::agents_search::hint(lang),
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
