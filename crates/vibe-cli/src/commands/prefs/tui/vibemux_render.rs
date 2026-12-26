#![deny(unsafe_code)]
//! Page body and confirmation composed from the settings UI's shared primitives.
use super::{
    agents_render::show,
    state::PrefsApp,
    vibemux_pages::{self as pages, Draft, Field, VibemuxPagesState},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::{Role, Theme, Tier},
        ui::{
            DangerModal,
            danger_modal_rich::ConfirmTone,
            editor_chrome::draw_agents_fkeys,
            hit_map::HitMap,
            system::panel::{ChromePanelSpec, Panel},
        },
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    text::{Line, Span},
};

fn panel(b: &mut Buffer, r: Rect, t: &Theme, title: &str, focus: bool) -> Rect {
    let title = if t.tier() == Tier::T0 {
        title.replace('‹', "<").replace('·', ".").replace('—', "-")
    } else {
        title.into()
    };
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
            inset_x: 1,
        },
        t,
        b,
    )
    .inner
}
/// Paint into the unified shell's page-body rectangle (no second shell inside it).
pub(crate) fn body(
    r: Rect,
    b: &mut Buffer,
    state: &VibemuxPagesState,
    page: usize,
    t: &Theme,
    l: UiLang,
) {
    if r.width < 12 || r.height < 3 {
        return;
    }
    let rows = pages::fields(page);
    let step = if r.height >= 23 { 2 } else { 1 };
    let selected = state.selected[page.min(3)].min(rows.len() - 1);
    let visible = ((r.height.saturating_sub(3)) / step).max(1) as usize;
    let start = (selected + 1).saturating_sub(visible);
    for (i, field) in rows.iter().enumerate().skip(start).take(visible) {
        let y = 1 + (i - start) as u16 * step;
        let active = i == selected;
        let marker = if active { "▸ " } else { "  " };
        let value = field.value(&state.draft, l);
        let control = if *field == Field::Program {
            state
                .editing
                .as_ref()
                .map(|text| format!("{text}▏"))
                .unwrap_or_else(|| format!("[ {value} ]"))
        } else if *field == Field::Grids {
            format!("[ {value} ]")
        } else if field.editable() {
            format!(" {value} ▾ ")
        } else {
            value
        };
        let value_width = Line::raw(&control).width() as u16;
        let label_width = r.width.saturating_sub(value_width + 1);
        let line = Line::styled(
            format!("{marker}{}", field.label(l)),
            if active {
                t.role_fg_bold(Role::Text)
            } else {
                t.text()
            },
        );
        if active {
            b.set_style(Rect::new(r.x, r.y + y, r.width, 1), t.surface_raised());
        }
        show(
            b,
            Rect {
                width: label_width,
                ..r
            },
            y,
            line,
            t,
        );
        show(
            b,
            Rect {
                x: r.right().saturating_sub(value_width),
                width: value_width,
                ..r
            },
            y,
            Line::styled(
                control,
                if active {
                    t.settings_pill()
                } else if field.editable() {
                    t.surface_band()
                } else {
                    t.dim()
                },
            ),
            t,
        );
    }
    let after = 1 + rows.len() as u16 * step;
    if page == 0 && after + 7 <= r.height {
        let card = panel(
            b,
            Rect::new(r.x, r.y + after + 1, r.width, 6),
            t,
            l.tr("Key check", "Проверка клавиши"),
            false,
        );
        let leader = Field::Leader.value(&state.draft, l);
        for (y, text) in [
            if state.received {
                l.tr(
                    "Terminal delivers the key (tested by pressing)",
                    "Терминал доставляет его (проверено нажатием)",
                )
                .into()
            } else {
                l.tr("Press {key} to test", "Нажмите {key} для проверки")
                    .replace("{key}", &leader)
            },
            l.tr(
                "Testing does not enable the backup key.",
                "Проверка не включает запасной вход.",
            )
            .into(),
            l.tr("No catalogue conflicts", "Конфликтов в каталоге нет")
                .into(),
            if leader == "Ctrl+B" {
                l.tr(
                    "Outer tmux may intercept Ctrl+B.",
                    "Внешний tmux может перехватить Ctrl+B.",
                )
                .into()
            } else {
                l.tr(
                    "F12 is the active leader key.",
                    "F12 — активная клавиша входа.",
                )
                .into()
            },
        ]
        .into_iter()
        .enumerate()
        {
            show(
                b,
                card,
                y as u16,
                Line::styled(text, if y == 0 { t.settings_accent() } else { t.dim() }),
                t,
            );
        }
    }
    if page == 2 {
        show(
            b,
            r,
            4,
            Line::styled(
                format!(
                    "{}: {}",
                    l.tr("Saved grids", "Сохранённых сеток"),
                    state.draft.prefs.grids.len()
                ),
                t.dim(),
            ),
            t,
        );
    }
    let note = if page == 0 {
        l.tr(
            "Grey values are fixed by vibemux.",
            "Серые значения заданы в vibemux.",
        )
    } else {
        l.tr(
            "Theme, mouse, slim bar, broadcast: session preview.",
            "Тема, мышь, строка и общий ввод: на время сеанса.",
        )
    };
    if page != 2 {
        show(
            b,
            r,
            r.height.saturating_sub(2),
            Line::styled(note, t.dim()),
            t,
        );
    }
    show(
        b,
        r,
        r.height - 1,
        Line::styled(
            format!(
                "{} L1 · {}: {}",
                l.tr("Write layer:", "Слой записи:"),
                l.tr("changed", "изменено"),
                state.dirty()
            ),
            t.role_fg(Role::Subtext),
        ),
        t,
    );
}
/// Called last, over the complete unified frame, while all underlying input is blocked.
pub(crate) fn modal(
    r: Rect,
    b: &mut Buffer,
    s: &VibemuxPagesState,
    t: &Theme,
    l: UiLang,
    hits: &mut HitMap,
) {
    let Some((field, focus)) = &s.confirm_reset else {
        return;
    };
    let note = if *field == Field::Leader {
        l.tr(
            "Commands will start with Ctrl+B.",
            "Команды теперь будут начинаться с Ctrl+B.",
        )
    } else {
        l.tr(
            "The current value will be replaced by its default.",
            "Текущее значение будет заменено значением по умолчанию.",
        )
    };
    hits.block(r);
    DangerModal::new(
        format!(
            "{}: {} → {}",
            field.label(l),
            field.value(&s.draft, l),
            field.value(&Draft::default(), l)
        ),
        vec![note.into()],
        l.tr(
            "Enter — cancel · Tab — switch · Esc — cancel",
            "Enter — отмена · Tab — к кнопке · Esc — отмена",
        ),
        l,
    )
    .with_title(l.tr("Reset setting?", "Сбросить настройку?"))
    .with_tone(ConfirmTone::Danger)
    .with_icon("⚠")
    .with_max_width(66)
    .with_buttons(l.tr("Cancel", "Отмена"), l.tr("Reset", "Сбросить"))
    .render_with_hits(r, b, t, focus, hits);
}
/// Adapter for the frame-06 shell; integration can call `body` and `modal` directly.
pub(crate) fn draw(
    r: Rect,
    b: &mut Buffer,
    app: &PrefsApp,
    s: &VibemuxPagesState,
    page: usize,
    hits: &mut HitMap,
) {
    if r.width < 20 || r.height < 10 {
        return;
    }
    let (t, l) = (&app.theme, app.lang);
    let title = pages::title(page, l);
    let frame = Rect::new(r.x, r.y + 1, r.width, r.height - 4);
    let mut right = frame;
    if r.width >= 72 {
        let width = (r.width / 3).clamp(18, 34);
        let tree = panel(
            b,
            Rect { width, ..frame },
            t,
            l.tr("Pages", "Страницы"),
            !app.form_focused,
        );
        let idx = app
            .rows
            .iter()
            .position(|row| row.id == format!("{}.{}", pages::GROUP_VIBEMUX, pages::PAGES[page].0))
            .unwrap_or(0);
        let start = (idx + 1).saturating_sub(tree.height as usize);
        for (y, row) in app
            .rows
            .iter()
            .skip(start)
            .take(tree.height as usize)
            .enumerate()
        {
            let active = start + y == idx;
            let prefix = if row.is_group {
                if app.folded.contains(&row.id) {
                    "▸ "
                } else {
                    "▾ "
                }
            } else {
                "  "
            };
            let name = pages::index(&row.id)
                .filter(|_| row.id != pages::GROUP_VIBEMUX)
                .map(|p| pages::title(p, l))
                .unwrap_or_else(|| {
                    super::settings::localized_page_name(&row.id, &row.display_name, l)
                });
            show(
                b,
                tree,
                y as u16,
                Line::styled(
                    format!("{prefix}{name}"),
                    if active { t.settings_pill() } else { t.text() },
                ),
                t,
            );
        }
        right.x += width + 1;
        right.width -= width + 1;
    }
    let title = if r.width < 72 {
        format!("‹ vibemux · {title}   Tab — {}", l.tr("pages", "дерево"))
    } else {
        title.into()
    };
    let inner = panel(b, right, t, &title, app.form_focused);
    body(inner, b, s, page, t, l);
    show(
        b,
        r,
        0,
        Line::styled(
            l.tr(
                "Settings · user session (L1)",
                "Настройки · сеанс пользователя (L1)",
            ),
            t.dim(),
        ),
        t,
    );
    let hint = if s.confirm_reset.is_some() {
        l.tr(
            "Confirmation · Cancel focused by default",
            "Подтверждение · по умолчанию выбрана «Отмена»",
        )
    } else {
        l.tr(
            "↑↓ setting · Enter edit · Del reset · Tab pages",
            "↑↓ настройка · Enter изменить · Del сброс · Tab страницы",
        )
    };
    show(
        b,
        r,
        r.height - 3,
        Line::styled(
            hint,
            if s.confirm_reset.is_some() {
                t.role_fg(Role::Love)
            } else {
                t.settings_accent()
            },
        ),
        t,
    );
    show(
        b,
        r,
        r.height - 2,
        Line::from(vec![
            Span::styled(
                format!("0 {} ▸ vibemux · ", l.tr("Settings", "Настройки")),
                t.dim(),
            ),
            Span::styled(
                format!("{}: {}", l.tr("unsaved changes", "не сохранено"), s.dirty()),
                t.role_fg(Role::Subtext),
            ),
        ]),
        t,
    );
    draw_agents_fkeys(
        Rect::new(r.x, r.bottom() - 1, r.width, 1),
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("Save", "Сохранить")),
            ("F3", l.tr("Reset", "Сброс")),
            ("F5", l.tr("Layer", "Слой")),
            ("F7", l.tr("Find", "Найти")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        b,
    );
    modal(frame, b, s, t, l, hits);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};
    #[test]
    fn vibemux_pages_capture() {
        for (suffix, l, tier, w, h) in [
            ("ru-T3-120x36", UiLang::Ru, Tier::T3, 120, 36),
            ("en-T3-120x36", UiLang::En, Tier::T3, 120, 36),
            ("ru-T0-120x36", UiLang::Ru, Tier::T0, 120, 36),
            ("ru-T3-64x24", UiLang::Ru, Tier::T3, 64, 24),
        ] {
            let mut app = super::super::vis1a_settings_frames::fixture(0, l, tier);
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            let mut declarations = app.registry.pages().to_vec();
            declarations.extend(pages::pages(l));
            app.registry = super::super::registry::PageRegistry::from(declarations);
            app.rebuild();
            app.select_search_target("vibe.prefs.vibemux.keys", None);
            app.form_focused = true;
            let mut state = VibemuxPagesState::default();
            state.key(0, KeyEvent::from(KeyCode::Enter));
            for name in ["06-settings-vibemux", "07-vibemux-del-confirm"] {
                if name.starts_with("07") {
                    state.key(0, KeyEvent::from(KeyCode::Delete));
                }
                let mut b = Buffer::empty(Rect::new(0, 0, w, h));
                b.set_style(b.area, app.theme.base());
                let banner = l.tr(
                    "vibevm  ▸  0 Settings  ▸  vibemux",
                    "vibevm  ▸  0 Настройки  ▸  vibemux",
                );
                show(
                    &mut b,
                    Rect::new(0, 0, w, 1),
                    0,
                    Line::styled(banner, app.theme.text()),
                    &app.theme,
                );
                show(
                    &mut b,
                    Rect::new(0, 1, w, 1),
                    0,
                    Line::styled(
                        l.tr(
                            "1 Agents   2 Files                          0 Settings",
                            "1 Агенты   2 Файлы                          0 Настройки",
                        ),
                        app.theme.settings_pill(),
                    ),
                    &app.theme,
                );
                draw(
                    Rect::new(0, 2, w, h - 2),
                    &mut b,
                    &app,
                    &state,
                    0,
                    &mut HitMap::default(),
                );
                let text: String = b.content.iter().map(|c| c.symbol()).collect();
                if tier == Tier::T0 {
                    assert!(!text.contains(['⚠', '→', '╭', '╰', '│', '─']), "{text}");
                    assert!(b.content.iter().all(|c| !c.fg.to_string().starts_with('#')
                        && !c.bg.to_string().starts_with('#')));
                }
                assert!(text.contains("F12"));
                assert!(text.contains("Ctrl+B") || name.starts_with("06"));
                if name.starts_with("06") {
                    assert!(
                        text.contains(l.tr("Key check", "Проверка клавиши")),
                        "{text}"
                    );
                }
                if name.starts_with("07") {
                    assert!(text.contains(l.tr("Reset setting?", "Сбросить настройку?")));
                }
                if let Ok(dir) = std::env::var("VIS2_FRAMES_DIR") {
                    std::fs::create_dir_all(&dir).unwrap();
                    std::fs::write(
                        std::path::Path::new(&dir).join(format!("{name}-{suffix}.ansi")),
                        super::super::vis1a_settings_frames::ansi(&b),
                    )
                    .unwrap();
                }
            }
        }
    }
    #[test]
    fn vibemux_pages_all_bodies_keep_selected_labels() {
        for l in [UiLang::Ru, UiLang::En] {
            for tier in [Tier::T0, Tier::T3] {
                let t = Theme::new(PaletteName::MisanthropicDark, tier);
                for page in 0..3 {
                    for (i, field) in pages::fields(page).iter().enumerate() {
                        let mut s = VibemuxPagesState::default();
                        s.selected[page] = i;
                        let mut b = Buffer::empty(Rect::new(0, 0, 60, 16));
                        body(b.area, &mut b, &s, page, &t, l);
                        let text: String = b.content.iter().map(|c| c.symbol()).collect();
                        assert!(text.contains(field.label(l)), "{text}");
                        assert!(text.contains(l.tr("Write layer:", "Слой записи:")));
                    }
                }
            }
        }
    }
}
