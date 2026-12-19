#![deny(unsafe_code)]
//! The draw pass: the status line, the flattened scrollable table, and the
//! mode-aware footer keymap hint (PROP-036 §2.11, PROP-037 §5). All colour comes
//! from [`super::theme`]. The detail card, the Search Everywhere window, and the
//! F-key menus are drawn last, on top.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-036#tui");

use rat_widget::table::Table;
use rat_widget::table::textdata::{Cell, Row};
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Constraint, Layout, Rect};
use ratatui_core::style::Style;
use ratatui_core::text::{Line, Span};
use ratatui_core::widgets::{StatefulWidget, Widget};

use super::state::{App, DisplayMode, RowNode};
use super::theme::Role;
use super::ui::system::{
    empty::EmptyState,
    hint_bar::{HintBar, HintEntry},
    modal::{Modal, ModalBlock, ModalButton, ModalKind, ModalSpec},
    style::SystemStyle,
    wrap,
};
use super::{copy, modal, modes};
use crate::commands::tg_i18n::UiLang;

/// Draw the whole surface for this frame.
pub fn draw(area: Rect, buf: &mut Buffer, app: &mut App) {
    draw_labels(area, buf, app, &|_, k| k.into());
}
fn draw_labels(area: Rect, buf: &mut Buffer, app: &mut App, label: &dyn Fn(&str, &str) -> String) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    // Keep transient copy feedback separate from the action bar.
    let [status, body, feedback, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    render_status(status, buf, app);
    match app.display_mode {
        DisplayMode::Tabs => render_tabs(body, buf, app),
        _ => render_table(body, buf, app),
    }
    if app.tree.packages.is_empty() {
        EmptyState::paint(
            body,
            app.lang
                .tr("No packages in this project", "В проекте нет пакетов"),
            None,
            &app.theme,
            buf,
        );
    }
    render_footer(footer, buf, app, label);
    if app.help_open {
        render_help(area, buf, app, label);
    }

    // The card sits on top of everything, drawn last (§2.11).
    if app.modal_open {
        modal::draw(area, buf, app);
    }
    // Search Everywhere (F1) — a captive window over everything (PROP-037 §7.3).
    if let Some(search) = &app.search {
        super::search::render::draw(area, buf, search, &app.theme, app.lang);
    }
    // The F-key menus (F2/F3) — a captive dropdown (PROP-037 §7.1/§7.2).
    if app.menu.is_some() {
        super::menu::draw(area, buf, app);
    }
    // The quit-confirm dialog (PROP-037 §7.4) — drawn last, on top of everything.
    if app.confirm_quit {
        render_confirm_quit(area, buf, app);
    }
    // The copy-settings modal (Shift+F6) and its depth-2 file-dest overlay
    // (PROP-037 §10.2/§10.5). Copy-settings is drawn over the base; file-dest
    // is drawn over copy-settings when present — the fixed depth-2 cascade
    // (see `copy`'s module doc). Input capture mirrors this order in `input`.
    if app.copy_settings.is_some() {
        copy::render_settings(area, buf, app);
    }
    if app.file_dest.is_some() {
        copy::render_file_dest(area, buf, app);
    }
    if let Some(msg) = &app.flash {
        Widget::render(
            Line::styled(
                wrap::display(msg, app.theme.tier()),
                SystemStyle(&app.theme).heading(),
            ),
            feedback,
            buf,
        );
    }
}

/// Draw and record the actual rat-widget row geometry (including Tabs mode).
pub(crate) fn draw_with_hits(
    area: Rect,
    buf: &mut Buffer,
    app: &mut App,
    hits: &mut super::ui::hit_map::HitMap,
) {
    draw_live(area, buf, app, hits, &|_, k| k.into());
}
pub(crate) fn draw_live(
    area: Rect,
    buf: &mut Buffer,
    app: &mut App,
    hits: &mut super::ui::hit_map::HitMap,
    label: &dyn Fn(&str, &str) -> String,
) {
    use super::ui::hit_map::HitTarget;
    if area.is_empty() {
        return;
    }
    draw_labels(area, buf, app, label);
    hits.push(app.table.table_area, HitTarget::Pane(0));
    for (visible, rect) in app.table.row_areas.iter().enumerate() {
        let index = app.table.row_offset() + visible;
        if index < app.rows.len() {
            hits.push(*rect, HitTarget::Row { pane: 0, index });
        }
    }
    if app.modal_open
        || app.help_open
        || app.search.is_some()
        || app.menu.is_some()
        || app.confirm_quit
        || app.copy_settings.is_some()
        || app.file_dest.is_some()
    {
        hits.block(area);
    }
}

pub(super) fn hint<'a>(key: &'a str, label: &'a str, priority: u8) -> HintEntry<'a> {
    HintEntry {
        key,
        label,
        priority,
        is_help: key == "?",
    }
}
pub(super) fn button(label: &str) -> ModalButton<'_> {
    ModalButton {
        label,
        enabled: true,
        destructive: false,
    }
}
pub(super) fn dialog<'a>(
    kind: ModalKind,
    title: &'a str,
    blocks: Vec<ModalBlock<'a>>,
    hint_entries: Vec<HintEntry<'a>>,
) -> ModalSpec<'a> {
    ModalSpec {
        kind,
        title,
        blocks,
        buttons: vec![],
        focused_button: usize::MAX,
        max_width: 80,
        max_height: u16::MAX,
        hint_entries,
    }
}
pub(super) fn localized(lang: UiLang, text: &str) -> &str {
    if lang == UiLang::En {
        return text;
    }
    match text {
        "topological" => "топологический",
        "alphabetical" => "по алфавиту",
        "all" => "все",
        "sub-tables" => "подтаблицы",
        "tabs" => "вкладки",
        "Static" => "Статика",
        "Dynamic" => "Динамика",
        "No-boot" => "Без загрузки",
        "static dependencies" => "статические зависимости",
        "dynamic dependencies" => "динамические зависимости",
        "no-boot" => "без загрузки",
        "static" => "статич.",
        "dynamic" => "динам.",
        "none" => "нет",
        "— not reached from a declared root —" => "- недостижимы из объявленных корней -",
        "Display mode" => "Режим отображения",
        "Sort & shape" => "Сортировка и вид",
        "Sort by" => "Сортировать по",
        "Shape" => "Вид дерева",
        "Block order" => "Порядок блоков",
        "static-first" => "сначала статические",
        "dynamic-first" => "сначала динамические",
        "members as roots" => "участники как корни",
        "load-type forest" => "деревья по типу загрузки",
        "pruned tree" => "сокращённое дерево",
        "PNG export" => "Экспорт PNG",
        "origin" => "происхождение",
        "declared" => "объявлено",
        "suggested" => "предложено",
        "default" => "по умолчанию",
        "static-transitive" => "транзитивная статическая",
        "static-hard" => "жёсткая статическая",
        "when-forced" => "задано условием",
        "version" => "версия",
        "kind" => "тип",
        "load" => "загрузка",
        "condition" => "условие",
        "source" => "источник",
        "hash" => "хеш",
        "boot path" => "путь загрузки",
        "dependency" => "зависимость",
        "(none)" => "(нет)",
        "(unknown)" => "(неизвестно)",
        "registry" => "реестр",
        "override" => "переопределение",
        "path" => "путь",
        "embedded" => "встроенный",
        "local" => "локальный",
        _ => text,
    }
}
fn render_status(area: Rect, buf: &mut Buffer, app: &App) {
    let l = app.lang;
    let style = SystemStyle(&app.theme);
    let lane = match &app.tree.boot.static_md {
        Some(v) if v.state == super::super::model::LaneState::Unreadable => {
            l.tr("unreadable", "не читается").to_owned()
        }
        v => {
            let (b, n) = v.as_ref().map_or((0, 0), |v| (v.bytes, v.lines));
            format!("{b}{} / {n}{}", l.tr("b", "Б"), l.tr("L", "стр"))
        }
    };
    let mut spans = vec![Span::styled(
        format!(
            " {}: {}",
            l.tr("Packages", "Пакеты"),
            app.tree.packages.len()
        ),
        style.heading(),
    )];
    let mut width = spans[0].width();
    let mut add = |part: String, ink| {
        let span = Span::styled(format!("  {part}"), ink);
        if width + span.width() <= area.width as usize {
            width += span.width();
            spans.push(span);
        }
    };
    if !app.tree.diagnostics.is_empty() {
        add(
            format!(
                "! {} {}",
                app.tree.diagnostics.len(),
                l.tr("diag", "сообщ.")
            ),
            style.warning(),
        );
    }
    add(
        format!(
            "{} {}",
            l.tr("ordering", "порядок"),
            localized(l, app.ordering.label())
        ),
        style.text(),
    );
    add(
        format!(
            "{} {}",
            l.tr("mode", "режим"),
            localized(l, app.display_mode.label())
        ),
        style.text(),
    );
    add(
        format!("{} {lane}", app.tree.boot.static_lane_name),
        style.muted(),
    );
    add(
        format!("@spec {}", app.tree.in_place_specs.len()),
        style.muted(),
    );
    Widget::render(Line::from(spans), area, buf);
}
fn actions(app: &App, label: &dyn Fn(&str, &str) -> String) -> Vec<(String, &'static str)> {
    let l = app.lang;
    vec![
        (label("card.open", "Enter"), l.tr("Details", "Детали")),
        (label("confirm", "Esc"), l.tr("Quit", "Выход")),
        ("F1".into(), l.tr("Search", "Поиск")),
        (label("sort", "F2"), l.tr("Sort", "Порядок")),
        (label("mode", "F3"), l.tr("Mode", "Режим")),
        ("F4".into(), l.tr("Settings", "Настройки")),
        (label("copy", "F6"), l.tr("Copy", "Копировать")),
        (label("fold.toggle", "Space"), l.tr("Fold", "Свернуть")),
        ("?".into(), l.tr("Help", "Справка")),
    ]
}
fn render_footer(area: Rect, buf: &mut Buffer, app: &App, label: &dyn Fn(&str, &str) -> String) {
    let actions = actions(app, label);
    let entries: Vec<_> = actions
        .iter()
        .enumerate()
        .map(|(i, (key, text))| hint(key, text, i as u8))
        .collect();
    HintBar::paint(area, &entries, false, &app.theme, buf);
}
fn render_help(area: Rect, buf: &mut Buffer, app: &App, label: &dyn Fn(&str, &str) -> String) {
    let l = app.lang;
    let actions = actions(app, label);
    let mut rows: Vec<_> = actions.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    rows.extend([
        ("Shift+F6", l.tr("Copy settings", "Параметры копирования")),
        ("Up/Down", l.tr("Move", "Перемещение")),
        ("Left/Right", l.tr("Pan", "Прокрутка")),
        ("Shift+Left/Right", l.tr("Tab", "Вкладка")),
    ]);
    let close = l.tr("Close", "Закрыть");
    let mut spec = dialog(
        ModalKind::Message,
        l.tr("Help", "Справка"),
        vec![ModalBlock::KeyValue(rows)],
        vec![hint("Esc", close, 0)],
    );
    spec.buttons.push(button(close));
    spec.focused_button = 0;
    Modal::paint(area, &spec, &app.theme, buf);
}

/// The flattened, scrollable, selectable table (PROP-036 §2.2, §2.11).
fn render_table(area: Rect, buf: &mut Buffer, app: &mut App) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let rows = build_rows(app);
    let header = Row::new([
        Cell::from(app.lang.tr("name", "имя")),
        Cell::from(app.lang.tr("load", "загрузка")),
        Cell::from("S"),
        Cell::from("T"),
        Cell::from("C"),
    ])
    .style(Some(SystemStyle(&app.theme).column_header()));

    let table = Table::default()
        .rows(rows)
        .widths([
            Constraint::Fill(1),
            Constraint::Length(9),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
        ])
        .header(header)
        .column_spacing(1)
        .style(app.theme.text())
        // Explicit fg+bg so the selected row highlights whether or not the widget
        // holds keyboard focus.
        .select_row_style(Some(SystemStyle(&app.theme).active()));

    StatefulWidget::render(table, area, buf, &mut app.table);
}

fn render_tabs(area: Rect, buf: &mut Buffer, app: &mut App) {
    let [bar, table] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let s = SystemStyle(&app.theme);
    let tabs: Vec<_> = modes::group_order(app.static_first)
        .iter()
        .enumerate()
        .map(|(i, g)| {
            Span::styled(
                format!(" {} ", localized(app.lang, g.tab_label())),
                if i == app.tab { s.active() } else { s.muted() },
            )
        })
        .collect();
    Widget::render(Line::from(tabs), bar, buf);
    render_table(table, buf, app);
}

/// Build the coloured table rows for this frame, applying the horizontal pan to
/// the name cell only (`←`/`→`). The load cell and the `T`/`C`/`S` flags carry
/// their semantic colour (PROP-037 §2.2); subheader / separator rows are styled.
fn build_rows(app: &App) -> Vec<Row<'static>> {
    let theme = &app.theme;
    app.rows
        .iter()
        .map(|r| {
            let is_label = matches!(r.node, RowNode::Separator | RowNode::Subheader);
            let name: String = if is_label {
                r.name.clone()
            } else {
                r.name.chars().skip(app.h_offset).collect()
            };
            let name = if is_label {
                localized(app.lang, &name).to_string()
            } else if matches!(r.node, RowNode::Missing) {
                name.replace(
                    "(not in lockfile)",
                    app.lang.tr("(not in lockfile)", "(нет в файле блокировки)"),
                )
            } else {
                name
            };
            let name = tree_text(&name, theme);
            match r.node {
                RowNode::Package(_) | RowNode::InPlace(_) => Row::new([
                    Cell::from(name),
                    Cell::from(localized(app.lang, &r.load.to_string()).to_owned())
                        .style(Some(theme.load(r.load))),
                    // Column order S, T, C; each flag's ON colour is its column's
                    // own (S=Gold, T=Muted, C=Accent) so the three read at a
                    // glance, while OFF stays the shared dim style.
                    flag_cell(r.in_static, theme, Role::Gold),
                    flag_cell(r.transitive, theme, Role::Muted),
                    flag_cell(r.condition, theme, Role::Foam),
                ]),
                RowNode::Missing => Row::new([
                    Cell::from(name).style(Some(Style::new().fg(theme.color(Role::Love)))),
                    Cell::from("?").style(Some(theme.dim())),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ]),
                RowNode::Separator => Row::new([
                    Cell::from(name),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ])
                .style(Some(theme.dim())),
                RowNode::Subheader => Row::new([
                    Cell::from(name),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                    Cell::from(""),
                ])
                .style(Some(SystemStyle(theme).heading())),
            }
        })
        .collect()
}

/// A single-character flag cell: `●` in the column's own colour when on, `○`
/// in the shared dim flag-off style when off. The glyph comes from the theme
/// vocabulary (PROP-037 §2.2.2): ●/○ Tier ≥ 1, x/. Tier 0 — never a hardcoded
/// ASCII literal.
fn flag_cell(on: bool, theme: &super::theme::Theme, on_role: Role) -> Cell<'static> {
    if on {
        Cell::from(theme.glyphs().flag_on).style(Some(Style::new().fg(theme.color(on_role))))
    } else {
        Cell::from(theme.glyphs().flag_off).style(Some(theme.flag_off()))
    }
}

pub(super) fn tree_text(text: &str, theme: &super::theme::Theme) -> String {
    if SystemStyle(theme).mono() {
        wrap::display(text, theme.tier())
            .replace(['├', '┬', '┼', '┤'], "+")
            .replace('↳', ">")
    } else {
        text.to_owned()
    }
}
fn render_confirm_quit(area: Rect, buf: &mut Buffer, app: &App) {
    let l = app.lang;
    let cancel = l.tr("Cancel", "Отмена");
    let mut spec = dialog(
        ModalKind::Confirm,
        l.tr("Really quit?", "Действительно выйти?"),
        vec![ModalBlock::Paragraph(
            l.tr("Quit vibe tree?", "Выйти из vibe tree?"),
        )],
        vec![
            hint("Enter", l.tr("Select", "Выбрать"), 0),
            hint("Esc", cancel, 1),
            hint("Tab", l.tr("Focus", "Фокус"), 2),
        ],
    );
    spec.buttons = vec![button(cancel), button(l.tr("OK", "Выйти"))];
    spec.focused_button = usize::from(!app.confirm_cancel_focused);
    Modal::paint(area, &spec, &app.theme, buf);
}
