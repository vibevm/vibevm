#![deny(unsafe_code)]
//! The draw pass for the settings TUI (PROP-041 §3). Two panes: the left is
//! the page tree (selectable, scrollable), the right is the open page's
//! placeholder panel for S1 (S2 fills the form, §4). A status line and a
//! footer keymap hint frame the surface. All colour + glyphs come from the
//! shared [`crate::commands::tree::tui::theme::Theme`] — this module owns no
//! colour or glyph literal, so a restyle touches only the theme.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#tree-widget");

use rat_widget::table::Table;
use rat_widget::table::textdata::{Cell, Row};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Constraint, Layout, Rect};
use ratatui_core::symbols::border;
use ratatui_core::text::{Line, Span};
use ratatui_core::widgets::{StatefulWidget, Widget};
use ratatui_widgets::block::Block;

use super::state::PrefsApp;
use crate::commands::tree::tui::ui::Window;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};

/// Draw the whole settings surface for this frame.
pub(crate) fn draw_with_hits(area: Rect, buf: &mut Buffer, app: &mut PrefsApp, hits: &mut HitMap) {
    draw_live(area, buf, app, hits, &|_, k| k.into());
}
pub(crate) fn draw_live(
    area: Rect,
    buf: &mut Buffer,
    app: &mut PrefsApp,
    hits: &mut HitMap,
    label: &dyn Fn(&str, &str) -> String,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    buf.set_style(area, app.theme.panel());
    let [status, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);

    render_status(status, buf, app);
    render_body(body, buf, app, hits, label);
    let save = label("apply", "Ctrl+S");
    let focus = label("focus", "Tab");
    render_footer(footer, buf, app, &save, &focus);
    if footer.height > 0
        && app.open_page.as_deref() != Some(super::settings::PAGE_KEYBOARD_SHORTCUTS)
    {
        let prefix = app
            .lang
            .tr(" ↑↓ Move · Tab Switch pane · ", " ↑↓ Выбор · Tab Панель · ")
            .replace("Tab", &focus);
        let label = app
            .lang
            .tr("Ctrl+S Save", "Ctrl+S Сохранить")
            .replace("Ctrl+S", &save);
        let prefix = footer_separators(&app.theme, &prefix);
        let x = footer.x.saturating_add(Line::raw(prefix).width() as u16);
        let width = Line::raw(label).width() as u16;
        if x.saturating_add(width) <= footer.right() {
            hits.push(
                Rect::new(x, footer.y, width, 1),
                HitTarget::SettingsAction(0),
            );
        }
    }

    if let Some(choice) = app.unsaved_choice() {
        hits.block(area);
        render_unsaved(area, buf, app, choice, hits);
        return;
    }
    // The lint modal overlays the surface when open (PROP-041 §6 #lint-all).
    if let Some(lint) = &app.lint {
        hits.block(area);
        super::lint::render_lint_localized(area, buf, lint, &app.theme, app.lang);
    }
    // The Search Everywhere window overlays the surface when open (PROP-041 §7
    // #settings-search) — drawn last so it sits above the lint modal too.
    if let Some(search) = &app.search {
        hits.block(area);
        super::search::render::draw(area, buf, search, &app.theme, app.lang);
    }
}

/// The status line: the surface title + the active session context (project /
/// user-machine only) + the leaf-page count.
fn render_status(area: Rect, buf: &mut Buffer, app: &PrefsApp) {
    if area.width == 0 {
        return;
    }
    let label = app.theme.status_bar();
    let value = app.theme.status_value();
    let ctx_label = if app.ctx.has_project {
        app.lang.tr("project (L1+L2+L3)", "проект (L1+L2+L3)")
    } else {
        app.lang.tr("user-machine (L1 only)", "пользователь (L1)")
    };
    let page_count = app
        .registry
        .pages()
        .iter()
        .filter(|d| d.parent_id.is_some())
        .count();
    let spans = vec![
        Span::styled(" vibe prefs ", label),
        Span::styled(app.lang.tr("  session ", "  сеанс "), label),
        Span::styled(ctx_label, value),
        Span::styled(app.lang.tr("  pages ", "  страниц "), label),
        Span::styled(page_count.to_string(), value),
        Span::styled(
            app.flash
                .as_deref()
                .map(|s| format!("  {s}"))
                .unwrap_or_default(),
            app.theme.accent(),
        ),
    ];
    buf.set_style(area, label);
    Widget::render(Line::from(spans), area, buf);
}

/// The two-pane body: the page tree on the left, the open page on the right.
fn render_body(
    area: Rect,
    buf: &mut Buffer,
    app: &mut PrefsApp,
    hits: &mut HitMap,
    label: &dyn Fn(&str, &str) -> String,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let [tree_pane, page_pane] = Layout::horizontal([
        Constraint::Length((area.width / 3).clamp(16, 40)),
        Constraint::Min(0),
    ])
    .areas(area);
    hits.push(tree_pane, HitTarget::Pane(0));
    hits.push(page_pane, HitTarget::Pane(1));
    render_tree(tree_pane, buf, app);
    for (visible, rect) in app.table.row_areas.iter().enumerate() {
        let index = app.table.row_offset() + visible;
        if index < app.rows.len() {
            hits.push(*rect, HitTarget::Row { pane: 0, index });
        }
    }
    render_open_page(page_pane, buf, app, hits, label);
}

fn pane_block(app: &PrefsApp, focused: bool, title: &str) -> Block<'static> {
    let theme = &app.theme;
    let g = theme.glyphs();
    let frame = if theme.tier().uses_ascii_frames() {
        border::Set {
            top_left: g.corner_tl,
            top_right: g.corner_tr,
            bottom_left: g.corner_bl,
            bottom_right: g.corner_br,
            horizontal_top: g.tree_horizontal,
            horizontal_bottom: g.tree_horizontal,
            vertical_left: g.tree_vertical,
            vertical_right: g.tree_vertical,
        }
    } else {
        border::ROUNDED
    };
    let title = if focused {
        format!(" {} {title} ", g.flag_on)
    } else {
        format!(" {title} ")
    };
    Block::bordered()
        .border_set(frame)
        .border_style(if focused {
            theme.accent()
        } else {
            theme.border()
        })
        .title(Line::styled(title, theme.title()))
        .style(theme.panel())
}

/// The flattened, scrollable, selectable page tree (PROP-041 §3 #tree-widget).
fn render_tree(area: Rect, buf: &mut Buffer, app: &mut PrefsApp) {
    let block = pane_block(app, !app.form_focused, app.lang.tr("Pages", "Страницы"));
    let inner = block.inner(area);
    Widget::render(block, area, buf);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let rows = build_rows(app);
    let table = Table::default()
        .rows(rows)
        .widths([Constraint::Fill(1), Constraint::Length(8)])
        .style(app.theme.panel())
        .select_row_style(Some(app.theme.row_selection()));
    StatefulWidget::render(table, inner, buf, &mut app.table);
}

/// Build the coloured rows for this frame. The origin hint carries the theme's
/// accent colour so a shadowed value reads at a glance (PROP-041 §3
/// `#tree-shows-origin-hint`).
fn build_rows(app: &PrefsApp) -> Vec<Row<'static>> {
    app.rows
        .iter()
        .map(|r| {
            let hint = r
                .origin_hint
                .map(|o| format!("[{}]", o.label()))
                .unwrap_or_default();
            let bare = r
                .label
                .strip_suffix(&format!("  {hint}"))
                .unwrap_or(&r.label);
            let prefix = bare.strip_suffix(&r.display_name).unwrap_or("");
            let name = super::settings::localized_page_name(&r.id, &r.display_name, app.lang);
            let row = Row::new([
                Cell::from(format!("{prefix}{name}")),
                Cell::from(hint).style(Some(app.theme.accent())),
            ]);
            if r.is_group {
                use crate::commands::tree::tui::theme::Role;
                row.style(Some(app.theme.accent().bg(app.theme.color(Role::Base))))
            } else {
                row
            }
        })
        .collect()
}

/// The open page's pane (PROP-041 §4 `#edit-form`). When a page is open, a
/// themed titled panel frames the per-type edit form (built in
/// [`PrefsApp::open_selected`]); when none, a hint nudges the user to open one.
fn render_open_page(
    area: Rect,
    buf: &mut Buffer,
    app: &mut PrefsApp,
    hits: &mut HitMap,
    label: &dyn Fn(&str, &str) -> String,
) {
    let block = pane_block(app, app.form_focused, &open_title(app));
    let inner = block.inner(area);
    Widget::render(block, area, buf);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    if app.open_page.as_deref() == Some(super::settings::PAGE_KEYBOARD_SHORTCUTS) {
        use ratatui_widgets::paragraph::{Paragraph, Wrap};
        let summary = app.lang.tr(
            "Manage shortcuts in the workspace Shortcuts table.",
            "Настройте сочетания клавиш в таблице «Сочетания клавиш» рабочего пространства.",
        );
        Widget::render(
            Paragraph::new(summary).wrap(Wrap { trim: true }),
            inner,
            buf,
        );
        return;
    }
    if let (Some(inventory), Some(id)) = (&app.inventory, &app.open_page) {
        super::spot_render::render_with_hits(inventory, inner, buf, &app.theme, app.lang, id, hits);
        return;
    }
    match app.form.as_mut() {
        Some(form) => super::form::render::render_live(
            inner, buf, form, &app.prefs, &app.theme, app.lang, hits, label,
        ),
        None => {
            let body = app.lang.tr(
                " Select a page to preview its settings.",
                " Выберите страницу для просмотра настроек.",
            );
            if inner.height >= 1 {
                buf.set_stringn(
                    inner.x,
                    inner.y,
                    body,
                    inner.width as usize,
                    app.theme.dim(),
                );
            }
        }
    }
}

/// The right pane's title: the open page's display name, or "Settings".
fn open_title(app: &PrefsApp) -> String {
    app.open_page_title()
        .map(|name| {
            super::settings::localized_page_name(
                app.open_page.as_deref().unwrap_or(""),
                name,
                app.lang,
            )
        })
        .unwrap_or(app.lang.tr("Settings", "Настройки"))
        .to_owned()
}

/// The action-aware footer (PROP-041 §8 `#commands-are-actions`, PROP-037 §5.2):
/// lists the `vibe.prefs` actions **enabled** for the current context, drawn
/// from the live catalogue via [`super::catalogue::enabled_footer_keys`]. The
/// navigation keys (`↑↓` move, `←→`/Space fold, `Esc` back) are appended as
/// direct-hint entries because they are navigation, not catalogue actions
/// (mirroring the `vibe tree` footer, which mixes keymap actions + direct nav).
fn render_footer(area: Rect, buf: &mut Buffer, app: &PrefsApp, save: &str, focus: &str) {
    if area.width == 0 {
        return;
    }
    buf.set_style(area, app.theme.status_bar());
    let hint = if app.open_page.as_deref() == Some(super::settings::PAGE_KEYBOARD_SHORTCUTS) {
        app.lang.tr(
            " ↑↓ Select · Enter Edit · Tab Press keys · F5 Reset · Esc Back",
            " ↑↓ Выбор · Enter Правка · Tab Нажать · F5 Сброс · Esc Назад",
        )
    } else {
        app.lang.tr(
            " ↑↓ Move · Tab Switch pane · Ctrl+S Save · ←/→ Change · Esc Back · q Quit",
            " ↑↓ Выбор · Tab Панель · Ctrl+S Сохранить · ←/→ Изменить · Esc Назад · q Выход",
        )
    };
    let hint = if app.open_page.as_deref() == Some(super::settings::PAGE_KEYBOARD_SHORTCUTS) {
        hint.to_owned()
    } else {
        hint.replace("Ctrl+S", save).replace("Tab", focus)
    };
    let hint = footer_separators(&app.theme, &hint);
    Widget::render(Line::styled(hint, app.theme.key_desc()), area, buf);
}

pub(super) fn footer_separators<'a>(
    theme: &crate::commands::tree::tui::theme::Theme,
    hint: &'a str,
) -> std::borrow::Cow<'a, str> {
    if theme.tier().uses_ascii_frames() {
        hint.replace('·', "|")
            .replace("↑↓", "Up/Dn")
            .replace("←/→", "<-/->")
            .into()
    } else {
        hint.into()
    }
}

fn render_unsaved(area: Rect, buf: &mut Buffer, app: &PrefsApp, choice: usize, hits: &mut HitMap) {
    let title = app
        .lang
        .tr(" Unsaved changes ", " Несохранённые изменения ");
    let inner = Window::centered(
        area,
        buf,
        Line::styled(title, app.theme.title()),
        area.width.min(42),
        area.height.min(7),
        &app.theme,
    );
    let options = [
        app.lang.tr("Save & exit", "Сохранить и выйти"),
        app.lang.tr("Discard & exit", "Выйти без сохранения"),
        app.lang.tr("Cancel", "Отмена"),
    ];
    for (i, option) in options.iter().enumerate() {
        if i >= inner.height as usize {
            break;
        }
        let style = if i == choice {
            app.theme.accent()
        } else {
            app.theme.text()
        };
        let label_width = Line::raw(*option).width() as u16 + 3;
        if label_width <= inner.width {
            hits.push(
                Rect::new(inner.x, inner.y + i as u16, label_width, 1),
                HitTarget::UnsavedSettings(i),
            );
        }
        let g = app.theme.glyphs();
        let marker = if i == choice { g.flag_on } else { g.flag_off };
        buf.set_stringn(
            inner.x,
            inner.y + i as u16,
            format!(" {marker} {option}"),
            inner.width as usize,
            style,
        );
    }
}

pub(super) fn footer_hint(
    theme: &crate::commands::tree::tui::theme::Theme,
    lang: crate::commands::tg_i18n::UiLang,
    width: u16,
    keys: &dyn Fn(&str, &str) -> String,
) -> (String, String) {
    let live = |text: &str| {
        footer_separators(theme, text)
            .replace("Tab", &keys("focus", "Tab"))
            .replace("Ctrl+S", &keys("apply", "Ctrl+S"))
            .replace(" r ", &format!(" {} ", keys("reset", "r")))
    };
    let save = lang.tr("Ctrl+S Save", "Ctrl+S Сохранить");
    let full = lang.tr(
        " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Change · Tab Switch · Esc Back · q Quit",
        " ↑↓ выбор · Ctrl+S Сохранить · r Сброс · ←/→ Изменить · Tab Панель · Esc Назад · q Выход",
    );
    let medium = lang.tr(
        " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Change",
        " ↑↓ выбор · Ctrl+S Сохранить · r Сброс · ←/→ Изменить",
    );
    for hint in [full, medium] {
        if Line::raw(live(hint)).width() <= usize::from(width) {
            return (live(hint), live(save));
        }
    }
    (
        live(lang.tr(
            " ↑↓ move · Ctrl+S Save · r Reset · ←/→ Edit",
            " ↑↓ выбор · Ctrl+S сохр. · r сброс · ←/→ изм.",
        )),
        live(lang.tr("Ctrl+S Save", "Ctrl+S сохр.")),
    )
}
