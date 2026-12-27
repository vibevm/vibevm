#![deny(unsafe_code)]
use super::{
    agents_pages_state::Value,
    settings_agents_pages::{self as pages, Field::*},
    state::PrefsApp,
};
use crate::commands::tree::tui::{
    theme::{Role, Theme, Tier},
    ui::{
        DangerModal, DangerRow,
        hit_map::HitMap,
        system::panel::{ChromePanelSpec, Panel},
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
type L = Line<'static>;
fn span(s: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(s.into(), style)
}
pub(super) fn show(b: &mut Buffer, r: Rect, y: u16, line: L, t: &Theme) {
    if y >= r.height {
        return;
    }
    let mut line = line;
    if t.tier() == Tier::T0 {
        for s in &mut line.spans {
            s.content = s
                .content
                .replace(['▸', '▌'], ">")
                .replace(['▾', '▼'], "v")
                .replace('●', "*")
                .replace('○', "o")
                .replace(['─', '—'], "-")
                .replace('·', ".")
                .replace(['▣', '▢'], "#")
                .replace('◉', "@")
                .replace('⇄', "=")
                .replace(['×', '⊘'], "x")
                .replace('☾', "*")
                .replace('⏳', "!")
                .replace('█', "#")
                .replace('░', ".")
                .replace(['«', '»'], "\"")
                .replace('✎', "_")
                .replace('…', "...")
                .replace("↑↓", "UD")
                .replace("←→", "LR")
                .into()
        }
    }
    b.set_line(r.x, r.y + y, &line, r.width);
}
pub(super) fn panel(b: &mut Buffer, r: Rect, t: &Theme, title: &str, focus: bool) -> Rect {
    Panel::paint_chrome(
        r,
        ChromePanelSpec {
            left_title: Line::styled(format!(" {title} "), t.role_fg_bold(Role::Text)),
            right_title: None,
            bottom_right: None,
            border_style: if focus {
                t.settings_accent()
            } else {
                t.border()
            },
            bg: t.base(),
            rounded: false,
            focused: focus,
            inset_x: 0,
        },
        t,
        b,
    )
    .inner
}
pub(super) fn control(v: Value, app: &PrefsApp, sel: bool) -> L {
    let (t, l) = (&app.theme, app.lang);
    let band = t.surface_band();
    let mut line = L::default();
    if sel && let Some(s) = &app.agents.edit {
        return Line::styled(format!(" {s}▌"), t.settings_pill());
    }
    match v {
        Value::Drop(s) => line.push_span(span(
            format!(" {s} ▾ "),
            if sel { t.selection() } else { band },
        )),
        Value::Text(s) => line.push_span(span(format!(" {s} ✎ "), band)),
        Value::Toggle(on) => {
            for (yes, label) in [(true, l.tr("yes", "да")), (false, l.tr("no", "нет"))] {
                let active = on == yes;
                line.push_span(span(
                    format!(" {}{label} ", if active { "● " } else { "" }),
                    if active && yes {
                        t.section_badge(Role::Success)
                    } else if active {
                        t.settings_pill()
                    } else {
                        band.patch(t.role_fg(Role::Muted))
                    },
                ))
            }
        }
        Value::Radio(i, opts) => {
            for (j, s) in opts.iter().enumerate() {
                line.push_span(span(
                    format!("{} {s}  ", if i == j { "●" } else { "○" }),
                    if i == j {
                        t.role_fg_bold(Role::Text)
                    } else {
                        t.role_fg(Role::Subtext)
                    },
                ))
            }
        }
        Value::Segments(n) => {
            for k in [5000, 10000, 25000, 50000, 0] {
                let custom = ![5000, 10000, 25000, 50000].contains(&n);
                let text = if k > 0 {
                    format!("{}{}", k / 1000, l.tr("k", " тыс"))
                } else if custom {
                    n.to_string()
                } else {
                    l.tr("custom…", "своё…").into()
                };
                line.push_span(span(
                    format!(" {text} "),
                    if n == k || k == 0 && custom {
                        t.settings_pill()
                    } else {
                        band
                    },
                ))
            }
        }
        Value::Action => {}
    }
    line
}
fn grants(app: &PrefsApp, w: usize, label: &str) -> Vec<L> {
    let (t, l, a) = (&app.theme, app.lang, &app.agents);
    let mut lines = vec![
        L::default(),
        Line::styled(
            l.tr(
                "Programs allowed to write to the clipboard",
                "Кому уже разрешено писать в буфер",
            ),
            t.dim(),
        ),
    ];
    let table = |p: &str, n: &str, access: &str, date: &str, header: bool| {
        let mut line = L::default();
        let widths = if w >= 77 {
            [13, 26, 12, 17]
        } else {
            [11, 19, 9, 13]
        };
        for (i, (s, width)) in [p, n, access, date].into_iter().zip(widths).enumerate() {
            let style = if header {
                t.surface_band().patch(t.role_fg(Role::Muted))
            } else {
                match i {
                    0 => t.role_fg_bold(Role::Text),
                    2 => t.role_fg(Role::Success),
                    _ => t.role_fg(Role::Subtext),
                }
            };
            line.push_span(span(format!("{s:width$.width$}"), style))
        }
        line
    };
    lines.push(table(
        l.tr("Program", "Программа"),
        l.tr("Agents", "Агенты"),
        l.tr("Access", "Доступ"),
        l.tr(
            "Since",
            if w >= 77 {
                "С какого времени"
            } else {
                "С"
            },
        ),
        true,
    ));
    for p in &a.draft.grants {
        let data = a.details.get(p);
        lines.push(table(
            p,
            data.map_or("—", |d| &d.0),
            l.tr("write", "запись"),
            data.map_or("—", |d| &d.1),
            false,
        ))
    }
    let n = a.draft.grants.len();
    let hint = match n {
        0 => l.tr("no permissions", "разрешений нет"),
        2 if w >= 77 => l.tr(
            "both programs will ask again before writing",
            "обе программы снова спросят перед записью",
        ),
        _ => l.tr("ask again before writing", "снова спрашивать при записи"),
    };
    lines.push(L::default());
    lines.push(Line::from(vec![
        span(
            format!(" {label} "),
            t.surface_band().patch(if n > 0 {
                t.role_fg_bold(Role::Love)
            } else {
                t.role_fg(Role::Muted)
            }),
        ),
        span(format!("   {hint}"), t.dim()),
    ]));
    lines
}
fn block(app: &PrefsApp, row: &pages::Row, sel: bool, w: usize) -> Vec<L> {
    let (t, l) = (&app.theme, app.lang);
    let mut lines = vec![];
    if !row.section.is_empty() {
        let n = w.saturating_sub(row.section.chars().count() + 1);
        lines.push(L::default());
        lines.push(Line::from(vec![
            span(format!("{} ", row.section), t.role_fg_bold(Role::Iris)),
            span(rule(n), t.border()),
        ]));
    }
    let f = row.field;
    if f == Reset {
        return grants(app, w, &row.label);
    }
    let a = &app.agents;
    let mut value = match f {
        Notice(name) => Value::Toggle(a.notices.flags[name]),
        SearchHistory => Value::Toggle(a.search_history),
        Activity(i) => a.activity.value(i, l),
        Muted => Value::Text(a.notices.muted.join(", ")),
        TargetWindows => Value::Toggle(a.windows()),
        _ => f.value(&a.draft, l),
    };
    if f == Teams
        && a.windows()
        && let Value::Radio(i, opts) = &mut value
    {
        opts.truncate(2);
        *i = (*i).min(1);
    }
    if f == Shell && app.agents.draft.shell.is_empty() && !app.agents.default_shell.is_empty() {
        value = Value::Drop(format!(
            "{} · {}",
            l.tr("default", "по умолчанию"),
            app.agents.default_shell
        ));
    }
    if w < 64
        && f == Cursor
        && let Value::Radio(_, ref mut opts) = value
    {
        opts[2] = "_";
    }
    let val = if w < 64 && f == Scroll && app.agents.edit.is_none() {
        let n = app.agents.draft.scrollback;
        let text = if n % 1000 == 0 {
            format!("{}{}", n / 1000, l.tr("k", " тыс"))
        } else {
            n.to_string()
        };
        Line::from(vec![
            span("‹ ", t.dim()),
            span(format!(" {text} "), t.settings_pill()),
            span(" ›", t.dim()),
        ])
    } else {
        control(value, app, sel)
    };
    let label = &row.label;
    let col = if w >= 77 { 40 } else { (w / 2).min(24) };
    let split = label.chars().count() >= col || col + val.width().saturating_sub(2) > w;
    let style = if sel {
        t.role_fg_bold(Role::Text)
    } else {
        t.role_fg(Role::Text)
    };
    let mut line = Line::styled(format!("{label:col$}"), style);
    if split {
        lines.push(line);
        if matches!(f, Awake | Teams | Outside) && val.width() > w {
            lines.extend(val.spans.into_iter().map(Line::from));
        } else {
            lines.push(val)
        }
    } else {
        line.spans.extend(val.spans);
        lines.push(line)
    }
    if f == SearchHistory {
        let size = l.tr("Index size", "Размер индекса");
        let note = format!("  {size}: {}", app.history_size());
        lines.push(Line::styled(note, t.dim()));
    }
    if f == Guard {
        lines.push(Line::styled(
            l.tr(
                "if a command is still running",
                "если в ней ещё работает команда",
            ),
            t.dim(),
        ))
    }
    if f == Teams {
        let help=l.tr("vibevm enables this Claude feature via an environment variable at launch; Anthropic marks it experimental", "vibevm включает эту функцию Claude переменной окружения при запуске; у Anthropic она помечена как экспериментальная");
        let mut line = String::new();
        for word in help.split_whitespace() {
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > w {
                lines.push(Line::styled(std::mem::take(&mut line), t.dim()));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(Line::styled(line, t.dim()));
        if a.windows() {
            lines.push(Line::styled(
                l.tr(
                    "on Windows — in one process",
                    "на Windows — в одном процессе",
                ),
                t.dim(),
            ));
        }
    }
    let note = match f {
        Threshold if sel && w < 70 => l.tr(
            "Paste a link to the file instead of long text.",
            "Вместо длинного текста вставляется ссылка на файл.",
        ),
        Threshold if sel => l.tr(
            "Long text is sent as a file; a link goes into the input.",
            "Длинный текст уходит агенту файлом, а в ввод — ссылка на него.",
        ),
        Scroll if sel && w < 70 => l.tr(
            "5 · 10 · 25 · 50k · custom… 10k ≈ 4 MB/window",
            "5 · 10 · 25 · 50 тыс · своё… 10 тыс ≈ 4 МБ/окно",
        ),
        Scroll if sel => l.tr(
            "More lines use more memory per window: 10k ≈ 4 MB.",
            "Больше строк — больше памяти на каждое окно: 10 тыс ≈ 4 МБ.",
        ),
        _ => "",
    };
    if !note.is_empty() {
        lines.push(Line::styled(format!("  {note}"), t.dim()))
    }
    lines
}
fn body(app: &mut PrefsApp, page: usize, b: &mut Buffer, r: Rect) {
    let (t, l) = (&app.theme, app.lang);
    let w = r.width.saturating_sub(4) as usize;
    let compact = w < 75 || r.height < 26;
    let inner = Rect::new(r.x + 2, r.y, w as u16, r.height);
    let rows = app.agents.page_rows(page, l);
    let idx = app.agents.selected[page].min(rows.len().saturating_sub(1));
    let blocks: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| block(app, row, i == idx, w))
        .collect();
    let end = r.height.saturating_sub(if compact { 2 } else { 4 }) as usize;
    let intro = if compact { 0 } else { 2 };
    let mut start = if blocks.iter().map(Vec::len).sum::<usize>() + intro <= end {
        0
    } else {
        app.agents.offset[page].min(idx)
    };
    while start < idx
        && blocks[start..=idx].iter().map(Vec::len).sum::<usize>()
            + if start == 0 { intro } else { 0 }
            > end
    {
        start += 1
    }
    app.agents.offset[page] = start;
    let mut y = 0;
    if start == 0 && !compact {
        show(
            b,
            inner,
            1,
            Line::styled(pages::description(page, l), t.role_fg(Role::Subtext)),
            t,
        );
        y = intro;
    }
    for (i, lines) in blocks.into_iter().enumerate().skip(start) {
        if y + lines.len() > end && i != idx {
            let names = rows[i..]
                .iter()
                .take(if compact { 1 } else { 3 })
                .map(|r| r.label.to_lowercase())
                .collect::<Vec<_>>()
                .join(", ");
            show(
                b,
                inner,
                end as u16,
                Line::styled(
                    format!(
                        "▼ {} {}: {names}",
                        l.tr("more below", "ниже ещё"),
                        rows.len() - i
                    ),
                    t.dim(),
                ),
                t,
            );
            break;
        }
        let active = if rows[i].field == Reset {
            lines.len() - 1
        } else {
            usize::from(!rows[i].section.is_empty()) * 2
        };
        let skip = (lines.len() + y).saturating_sub(end);
        for (j, line) in lines.into_iter().enumerate().skip(skip) {
            if i == idx && (j == active || rows[i].field == Scroll && j > active) {
                b.set_style(
                    Rect::new(r.x, r.y + y as u16, r.width, 1),
                    t.surface_raised(),
                );
                stripe(b, r, y as u16, t)
            }
            show(b, inner, y as u16, line, t);
            y += 1;
        }
    }
    let local =
        matches!(rows.get(idx).map(|r|r.field),Some(Activity(i)) if app.agents.activity.local(i));
    let layer = if local {
        format!(
            "L3 ({}) · {}: {}",
            l.tr("local", "локальный"),
            l.tr("changed", "изменено"),
            app.agents.dirty
        )
    } else if r.width < 72 && !app.agents.layer_info {
        format!(
            "{}: L1 · {}: {}",
            l.tr("Layer", "Слой"),
            l.tr("changed", "изменено"),
            app.agents.dirty
        )
    } else if app.agents.layer_info {
        l.tr(
            "L1 only · user settings",
            "Только L1 · пользовательские настройки",
        )
        .into()
    } else {
        format!(
            "{} L1 ({}) · {}: {}",
            l.tr("Write layer:", "Слой записи:"),
            l.tr("user", "пользователь"),
            l.tr("changed", "изменено"),
            app.agents.dirty
        )
    };
    show(
        b,
        inner,
        r.height.saturating_sub(if compact { 1 } else { 2 }),
        Line::styled(layer, t.role_fg(Role::Subtext)),
        t,
    );
}
pub(super) fn draw(inner: Rect, b: &mut Buffer, app: &mut PrefsApp, page: usize) {
    if inner.height < 4 || inner.width < 8 {
        return;
    }
    app.load_controls();
    if matches!(page, 9 | 10) {
        super::agents_security::draw(app, page, b, inner);
        show(b, inner, inner.height - 1, layer(app), &app.theme);
    } else if !super::agents_render_more::draw(app, page, b, inner) {
        body(app, page, b, inner)
    }
}
pub(super) fn modal(frame: Rect, b: &mut Buffer, app: &PrefsApp, hits: &mut HitMap) {
    let (l, t) = (app.lang, &app.theme);
    if let Some(state) = &app.agents.reset_confirm {
        let rows = app
            .agents
            .draft
            .grants
            .iter()
            .map(|p| DangerRow {
                glyph: String::new(),
                glyph_role: Role::Muted,
                name: p.clone(),
                detail: app
                    .agents
                    .details
                    .get(p)
                    .map(|d| d.0.clone())
                    .unwrap_or_default(),
                status: String::new(),
                status_role: Role::Muted,
            })
            .collect();
        let n = app.agents.draft.grants.len();
        DangerModal::new(
            l.tr(
                "Programs will lose permission to write without asking:",
                "Программы потеряют право писать в буфер без вопроса:",
            ),
            vec![],
            "",
            l,
        )
        .with_title(if l == crate::commands::tg_i18n::UiLang::Ru {
            format!("Сбросить разрешения буфера обмена для всех провайдеров ({n})?")
        } else {
            format!("Reset clipboard permissions for all providers ({n})?")
        })
        .with_affected(
            "",
            rows,
            Some(format!(
                "{} {n} {}",
                l.tr("Reset", "Сброс"),
                l.tr("permissions", "разрешений")
            )),
        )
        .with_unaffected(vec![(
            String::new(),
            Role::Muted,
            l.tr(
                "Agents keep running; you will be asked before writes.",
                "Агенты продолжат работу; при записи вы увидите вопрос.",
            )
            .into(),
        )])
        .with_offset(8, 0)
        .with_max_width(78)
        .with_buttons(l.tr("Cancel", "Отмена"), l.tr("Reset", "Сбросить"))
        .render_with_hits(frame, b, t, state, hits);
    }
}

pub(super) fn layer(a: &PrefsApp) -> L {
    let (t, l) = (&a.theme, a.lang);
    let sub = t.role_fg(Role::Subtext);
    let changes = match a.agents.dirty {
        0 => l
            .tr("no unsaved changes", "несохранённых изменений нет")
            .into(),
        1 => l.tr("changed: 1 setting", "изменено: 1 настройка").into(),
        n => format!("{}: {n}", l.tr("changed", "изменено")),
    };
    if a.agents.layer_info {
        return Line::styled(
            l.tr(
                "L1 only · user settings",
                "Только L1 · пользовательские настройки",
            ),
            sub,
        );
    }
    Line::from(vec![
        span(l.tr("Write layer: ", "Слой записи: "), sub),
        span("L1", t.role_fg_bold(Role::Text)),
        span(
            format!(" ({}) · {changes}", l.tr("user", "пользователь")),
            sub,
        ),
    ])
}

pub(super) fn stripe(b: &mut Buffer, r: Rect, y: u16, t: &Theme) {
    show(b, r, y, Line::styled("▌", t.settings_accent()), t)
}

pub(super) fn meter(fill: usize, width: usize) -> (String, String) {
    ("█".repeat(fill), "░".repeat(width - fill))
}

pub(super) fn rule(n: usize) -> String {
    "─".repeat(n)
}
