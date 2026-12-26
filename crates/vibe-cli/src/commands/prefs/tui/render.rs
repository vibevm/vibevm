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

use ratatui_core::text::{Line, Span};
use ratatui_core::widgets::{StatefulWidget, Widget};

use super::state::PrefsApp;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::tree::tui::ui::system::{
    hint_bar::HintEntry,
    modal::{ListRow, Modal, ModalBlock, ModalKind, ModalSpec},
    panel::Panel,
    style::SystemStyle,
    wrap::truncate_tail,
};

/// Draw the whole settings surface for this frame.
pub(crate) fn draw_with_hits(area: Rect, buf: &mut Buffer, app: &mut PrefsApp, hits: &mut HitMap) {
    draw_live(area, buf, app, hits, &|_, k| k.into());
}
pub(crate) fn draw_live(
    area: Rect,
    buf: &mut Buffer,
    app: &mut PrefsApp,
    hits: &mut HitMap,
    _label: &dyn Fn(&str, &str) -> String,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    buf.set_style(area, app.theme.panel());
    if area.height < 5 {
        return;
    }
    let body = Rect::new(area.x, area.y + 1, area.width, area.height - 4);
    if area.width < 72 {
        let text = if app.form_focused {
            format!("‹ {} · {}", app.group(), app.page_name())
        } else {
            app.lang.tr("Pages", "Страницы").into()
        };
        buf.set_stringn(
            area.x,
            area.y,
            text,
            usize::from(area.width.saturating_sub(15)),
            app.theme.settings_accent(),
        );
        if area.width >= 30 {
            buf.set_string(
                area.right() - 14,
                area.y,
                if app.form_focused {
                    app.lang.tr("Tab — tree", "Tab — дерево")
                } else {
                    app.lang.tr("Tab — page", "Tab — форма")
                },
                app.theme.dim(),
            );
        }
    } else {
        render_status(Rect { height: 1, ..area }, buf, app);
    }
    render_body(body, buf, app, hits);
    agent_footer(area, buf, app, app.page_name(), hits);
    if app.danger_open() {
        hits.block(area);
    }
    if app.agents.reset_confirm.is_some() {
        super::agents_render::modal(body, buf, app, hits);
    }
    super::vibemux_render::modal(body, buf, &app.vibemux, &app.theme, app.lang, hits);
    app.danger_modal(body, buf, hits);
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
pub(super) fn agent_footer(
    r: Rect,
    b: &mut Buffer,
    app: &PrefsApp,
    title: &str,
    hits: &mut HitMap,
) {
    use crate::commands::tree::tui::theme::Role;
    let (t, l) = (&app.theme, app.lang);
    let compact = r.width < 72;
    let (name, hint, style) = if app.agents.host_confirm.is_some() {
        (
            l.tr("Confirmation", "Подтверждение"),
            l.tr("Enter cancels", "Ввод — отмена"),
            t.role_fg(Role::Love),
        )
    } else if app.danger_open() {
        (
            l.tr("Confirmation", "Подтверждение"),
            l.tr(
                "dangerous action — Cancel focused by default",
                "опасное действие — фокус по умолчанию на «Отмена»",
            ),
            t.role_fg(Role::Love),
        )
    } else {
        let hint = if app.agents.edit.is_some() {
            l.tr(
                "Enter — apply · Esc — cancel",
                "Enter — принять · Esc — отмена",
            )
        } else if !app.form_focused {
            l.tr(
                "↑↓ — page · Tab — settings",
                "↑↓ — страница · Tab — настройки",
            )
        } else if matches!(app.agent_page(), Some(9 | 10)) {
            l.tr(
                "↑↓ — scroll · Enter — refresh · Tab — pages",
                "↑↓ — прокрутка · Enter — обновить · Tab — к страницам",
            )
        } else if app.agent_page() == Some(8) && !app.agents.local_shells {
            if compact {
                l.tr(
                    "↑↓ host · Enter details · P test",
                    "↑↓ хост · Enter подробнее · П связь",
                )
            } else {
                l.tr("↑↓ — host · Enter — details · P — test connection · N — add · Del — remove","↑↓ — хост · Enter — подробнее · П — проверить связь · N — добавить · Del — убрать")
            }
        } else if compact {
            l.tr(
                "↑↓ field · ←→ value · Tab pages",
                "↑↓ настройка · ←→ значение · Enter · Tab",
            )
        } else {
            l.tr(
                "↑↓ — setting · ←→ — value · Enter — edit · Tab — pages · / — find",
                "↑↓ — настройка · ←→ — значение · Enter — изменить · Tab — к страницам · / — найти",
            )
        };
        (title, hint, t.settings_accent())
    };
    let count = app.dirty_count();
    let status = if count == 0 {
        l.tr("no unsaved changes", "несохранённых изменений нет")
            .to_owned()
    } else {
        format!(
            "{}: {count} · F2 — {}",
            l.tr("unsaved changes", "изменено и не сохранено"),
            l.tr("save", "сохранить")
        )
    };
    let status = if compact && count > 0 {
        status
    } else {
        let path = [l.tr("Settings", "Настройки"), app.group(), title]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ▸ ");
        format!("0 {path} · {status}")
    };
    super::agents_render::show(
        b,
        r,
        r.height - 3,
        Line::from(vec![
            Span::styled(format!("{name}: "), style),
            Span::styled(hint, t.role_fg(Role::Subtext)),
        ]),
        t,
    );
    super::agents_render::show(
        b,
        r,
        r.height - 2,
        Line::styled(
            app.flash.clone().unwrap_or(status),
            t.role_fg(Role::Subtext),
        ),
        t,
    );
    use crate::commands::tree::tui::ui::editor_chrome::draw_agents_fkeys;
    let keys = [
        ("F1", l.tr("Search", "Поиск")),
        ("F2", l.tr("Save", "Сохранить")),
        ("F3", l.tr("Reset", "Сброс")),
        ("F5", l.tr("Layer", "Слой")),
        ("F7", l.tr("Find", "Найти")),
        ("F9", l.tr("Ribbon", "Лента")),
        ("F10", l.tr("Exit", "Выход")),
    ];
    let small = [
        keys[0],
        ("F2", l.tr("Save", "Сохр")),
        keys[2],
        keys[5],
        keys[6],
    ];
    let area = Rect::new(r.x, r.bottom() - 1, r.width, 1);
    let slots: &[(&str, &str)] = if compact { &small } else { &keys };
    draw_agents_fkeys(area, slots, t, b);
    // Use the rendered key positions, including the spacing chosen by the shared bar.
    let row: String = (area.x..area.right())
        .map(|x| b[(x, area.y)].symbol())
        .collect();
    for &(key, label) in slots {
        let id = match key {
            "F2" => 0,
            "F3" => 4,
            "F5" => 1,
            _ => continue,
        };
        let text = format!("{key}: {label}");
        if let Some((before, _)) = row.split_once(&text) {
            hits.push(
                Rect::new(
                    area.x + before.chars().count() as u16,
                    area.y,
                    text.chars().count() as u16,
                    1,
                ),
                HitTarget::SettingsAction(id),
            );
        }
    }
}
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
            value,
        ),
    ];
    buf.set_style(area, label);
    Widget::render(Line::from(spans), area, buf);
}

/// The two-pane body: the page tree on the left, the open page on the right.
fn render_body(area: Rect, buf: &mut Buffer, app: &mut PrefsApp, hits: &mut HitMap) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    if area.width < 72 && app.form_focused {
        hits.push(area, HitTarget::Pane(1));
        render_open_page(area, buf, app, hits);
        return;
    }
    let [tree_pane, _, page_pane] = Layout::horizontal([
        Constraint::Length(if area.width < 72 {
            area.width
        } else {
            (area.width / 3).clamp(18, 34)
        }),
        Constraint::Length(1),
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
    if !page_pane.is_empty() {
        render_open_page(page_pane, buf, app, hits);
    }
}

fn render_tree(area: Rect, buf: &mut Buffer, app: &mut PrefsApp) {
    let inner = Panel::paint(
        area,
        app.lang.tr("Pages", "Страницы"),
        !app.form_focused,
        &app.theme,
        buf,
    );
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    if app.table.row_areas.is_empty()
        && app.folded.is_empty()
        && app.parent() == Some(super::settings::GENERAL)
        && !app.form_focused
    {
        app.folded = app
            .rows
            .iter()
            .filter(|r| r.is_group && r.id != super::settings::GENERAL)
            .map(|r| r.id.clone())
            .collect();
        app.rebuild();
    }
    if let Some(parent) = app.parent().map(str::to_owned)
        && app.folded.remove(&parent)
    {
        app.rebuild();
    }
    let cursor = app.table.selected();
    if let Some(index) = app
        .rows
        .iter()
        .position(|row| Some(&row.id) == app.open_page.as_ref())
    {
        let parent = app
            .rows
            .iter()
            .position(|r| Some(r.id.as_str()) == app.parent())
            .unwrap_or(index);
        // Paint the open leaf, even when navigation rests on its group.
        app.table.select(Some(index));
        let low = (index + 1).saturating_sub(inner.height as usize);
        app.table
            .set_row_offset(app.table.row_offset().clamp(low, parent.max(low)));
    }
    let rows = build_rows(app, inner.width);
    let table = Table::default()
        .rows(rows)
        .widths([Constraint::Fill(1)])
        .style(app.theme.panel())
        .select_row_style(Some(if app.form_focused {
            SystemStyle(&app.theme).inactive()
        } else {
            SystemStyle(&app.theme).active()
        }));
    StatefulWidget::render(table, inner, buf, &mut app.table);
    if !app.form_focused
        && cursor
            .and_then(|i| app.rows.get(i))
            .is_some_and(|r| Some(r.id.as_str()) == app.parent())
    {
        app.table.select(cursor);
    }
    for y in inner.y..inner.bottom() {
        for x in inner.x..inner.right() {
            if buf[(x, y)].bg == ratatui_core::style::Color::Reset {
                buf[(x, y)].set_style(app.theme.base());
            }
        }
    }
}

/// Build the coloured rows for this frame. The origin hint carries the theme's
/// accent colour so a shadowed value reads at a glance (PROP-041 §3
/// `#tree-shows-origin-hint`).
fn build_rows(app: &PrefsApp, width: u16) -> Vec<Row<'static>> {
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
            let style = SystemStyle(&app.theme);
            let text = truncate_tail(&format!("{prefix}{name}"), width as usize, app.theme.tier());
            let mut line = Line::raw(text);
            if !hint.is_empty() && line.width() + 2 + hint.len() <= width as usize {
                line.spans
                    .push(Span::styled(format!("  {hint}"), style.muted()));
            }
            let row = Row::new([Cell::from(line)]);
            if r.is_group {
                row.style(Some(style.heading()))
            } else {
                row
            }
        })
        .collect()
}

/// The open page's pane (PROP-041 §4 `#edit-form`). When a page is open, a
/// themed titled panel frames the per-type edit form (built in
/// [`PrefsApp::open_selected`]); when none, a hint nudges the user to open one.
fn render_open_page(area: Rect, buf: &mut Buffer, app: &mut PrefsApp, hits: &mut HitMap) {
    let mut title = open_title(app);
    if let Some(repo) = app.form.as_ref().and_then(|form| form.git_repo_name()) {
        title = truncate_tail(
            &format!("Git · {repo}"),
            usize::from(area.width.saturating_sub(6).min(76)),
            app.theme.tier(),
        );
    }
    let inner = super::agents_render::panel(buf, area, &app.theme, &title, app.form_focused);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    if let Some(page) = app.agent_page() {
        return super::agents_render::draw(inner, buf, app, page);
    }
    if let Some(page) = app.mux_page() {
        return super::vibemux_render::body(inner, buf, &app.vibemux, page, &app.theme, app.lang);
    }
    if app.open_page.as_deref() == Some("vibe.prefs.appearance.language")
        && app.form.as_ref().is_some_and(|f| !f.provenance_open)
    {
        return super::start::language(inner, buf, app);
    }
    if app.open_page.as_deref() == Some(super::settings::PAGE_KEYBOARD_SHORTCUTS) {
        use ratatui_widgets::paragraph::{Paragraph, Wrap};
        let summary = app.lang.tr(
            "Manage shortcuts in the workspace Shortcuts table.",
            "Настройте сочетания клавиш в таблице «Сочетания клавиш» рабочего пространства.",
        );
        Widget::render(
            Paragraph::new(format!(
                "{summary}\n\n{}",
                app.lang.tr("Saves immediately", "Сохраняется сразу")
            ))
            .wrap(Wrap { trim: true }),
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
        Some(form) => super::form::render::render_with_hits(
            inner, buf, form, &app.prefs, &app.theme, app.lang, hits,
        ),
        None => {}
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
pub(super) fn hint<'a>(key: &'a str, label: &'a str, priority: u8) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority,
        is_help: key == "?",
    }
}
fn render_unsaved(area: Rect, buf: &mut Buffer, app: &PrefsApp, choice: usize, hits: &mut HitMap) {
    let l = app.lang;
    // Preserve the cyclic keyboard order and stable dispatch IDs, starting at Cancel.
    let options = [
        (2, l.tr("Cancel", "Отмена")),
        (0, l.tr("Save & exit", "Сохранить и выйти")),
        (1, l.tr("Discard & exit", "Выйти без сохранения")),
    ];
    let spec = ModalSpec {
        kind: ModalKind::List,
        title: l.tr("Unsaved changes", "Несохранённые изменения"),
        blocks: vec![ModalBlock::ListRows(
            options
                .iter()
                .map(|&(id, label)| ListRow {
                    label,
                    active: choice == id,
                })
                .collect(),
        )],
        buttons: vec![],
        focused_button: 0,
        max_width: 50,
        max_height: 10,
        hint_entries: vec![
            hint("Enter", l.tr("Choose", "Выбрать"), 0),
            hint("Esc", l.tr("Cancel", "Отмена"), 1),
        ],
    };
    for (i, rect) in Modal::paint(area, &spec, &app.theme, buf).items {
        hits.push(rect, HitTarget::UnsavedSettings(options[i].0));
    }
}
