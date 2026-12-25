#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::{
    theme::PaletteName,
    ui::{
        DangerModalState,
        danger_modal_rich::{ConfirmTone, DangerRow},
        editor_chrome::*,
        system::panel::{ChromePanelSpec, Panel},
    },
};
use ratatui_core::text::Line;
fn ribbon(l: UiLang) -> AgentsRibbonSpec {
    let tabs = [
        ('A', 'А', "Agent", "Агент"),
        ('T', 'Т', "Text", "Текст"),
        ('V', 'В', "View", "Вид"),
        ('R', 'П', "Review", "Проверка"),
    ]
    .into_iter()
    .map(|(en, ru, a, b)| AgentsRibbonTab {
        key: if l == UiLang::Ru { ru } else { en },
        label: l.tr(a, b).into(),
    })
    .collect();
    let groups = [
        (
            27,
            "Launch",
            "Запуск",
            "+ New   From task",
            "+ Новый   Из задачи",
            "Repeat ×N   Templates",
            "Повторить ×N  Шаблоны",
        ),
        (
            23,
            "Control",
            "Управление",
            "Enter   Interrupt",
            "Войти   Прервать",
            "Continue   Reply",
            "Продолжить   Ответ",
        ),
        (
            24,
            "Context",
            "Контекст",
            "Send   Fork",
            "Передать   Ответвить",
            "Resume   Snapshot",
            "Возобновить   Снимок",
        ),
        (
            21,
            "Attention",
            "Внимание",
            "Next waiting",
            "Следующий ждущий",
            "Read   Mute",
            "Прочитано   Тише",
        ),
        (
            20,
            "Result",
            "Итог",
            "Changes   PR",
            "Изменения   PR",
            "Merge   Remove",
            "Слить   Убрать",
        ),
    ]
    .into_iter()
    .map(|(width, a, b, c, d, e, f)| AgentsRibbonGroup {
        width,
        label: l.tr(a, b).into(),
        row1: vec![l.tr(c, d).into()],
        row2: vec![l.tr(e, f).into()],
    })
    .collect();
    AgentsRibbonSpec {
        tabs,
        groups,
        active_tab: 0,
        expanded: true,
        right_context: "auth-retry".into(),
        all_commands_label: l.tr("All commands", "Все команды").into(),
    }
}
pub(super) fn backdrop(b: &mut Buffer, t: &Theme, l: UiLang, paused: bool) {
    let (w, h) = (b.area.width, b.area.height);
    let ascii = t.tier() == Tier::T0;
    let top = if w < 72 { 2 } else { 3 };
    let rh = agents_ribbon_height(w, h, true);
    draw_agents_ribbon(Rect::new(0, top, w, rh), &ribbon(l), t, b);
    let mut y = top + rh;
    if paused {
        draw_pause_banner(
            Rect::new(0, y, w, 1),
            l.tr(
                "since 14:20 · high load · 3 runs skipped",
                "с 14:20 · высокая нагрузка · пропущено 3 запуска",
            ),
            l.tr("R", "К"),
            l,
            t,
            b,
        );
        y += 1;
    }
    let height = h - y - 3;
    let width = 32;
    b.set_style(Rect::new(0, y, width, height), t.surface_band());
    let rail = |dy| Rect::new(0, y + dy, width, 1);
    b.set_string(
        1,
        y,
        l.tr(
            "Roster        6 · 2 waiting",
            "Состав              6 · 2 ждут",
        )
        .replace('·', if ascii { "|" } else { "·" }),
        t.role_fg_bold(Role::Text),
    );
    for (dy, title, n, role) in [
        (2, l.tr("Waiting for you", "Ждут вас"), 2, Role::Danger),
        (
            10,
            l.tr("Ready for review", "Готов к проверке"),
            1,
            Role::Success,
        ),
        (14, l.tr("Working", "Работают"), 2, Role::Foam),
        (21, l.tr("Finished", "Завершены"), 4, Role::Muted),
    ] {
        if dy < height {
            draw_section_header(rail(dy), title, n, role, dy != 21, t, b);
        }
    }
    for (dy, icon, name, program, time, note, role) in [
        (
            3,
            "◆",
            "auth-retry",
            "claude",
            "0:42",
            l.tr("Allow cargo test?", "Разрешить cargo test?"),
            Role::Danger,
        ),
        (
            7,
            "◆",
            "ui-polish",
            "codex",
            "3:10",
            l.tr("Option 1 or 2?", "Вариант 1 или 2?"),
            Role::Danger,
        ),
        (
            11,
            "✓",
            "docs-fix",
            "claude",
            "12m",
            l.tr("PR ready, tests green", "PR готов, тесты зелёные"),
            Role::Success,
        ),
        (
            15,
            "⠹",
            "migrate-db",
            "opencode",
            "5:21",
            l.tr("Editing schema.rs", "Правит schema.rs"),
            Role::Foam,
        ),
        (
            18,
            "⠼",
            "bench-x",
            "codex",
            "1:02",
            "cargo bench",
            Role::Foam,
        ),
    ] {
        if dy + 1 >= height {
            continue;
        }
        draw_card_frame(
            Rect {
                height: 2,
                ..rail(dy)
            },
            role,
            dy == 3,
            t,
            b,
        );
        b.set_string(2, y + dy, if ascii { "*" } else { icon }, t.role_fg(role));
        b.set_string(4, y + dy, name, t.role_fg_bold(Role::Text));
        b.set_string(16, y + dy, program, t.dim());
        b.set_string(27, y + dy, time, t.role_fg(role));
        b.set_string(4, y + dy + 1, note, t.key_desc());
    }
    if height >= 24 {
        for (i, line) in [
            l.tr("Pocket 7", "Карман 7"),
            "  retry.rs:88-90    auth-retry",
            "  CI #4121          bench-x",
        ]
        .into_iter()
        .enumerate()
        {
            b.set_string(1, h - 6 + i as u16, line, t.key_desc());
        }
    }
    let stage = Rect::new(width, y, w - width, height);
    let inner = Panel::paint_chrome(
        stage,
        ChromePanelSpec {
            left_title: Line::styled(
                if ascii {
                    " auth-retry | claude | feat/auth-retry "
                } else {
                    " ◆ auth-retry · claude · feat/auth-retry "
                },
                t.role_fg_bold(Role::Text),
            ),
            right_title: Some(Line::styled(
                l.tr(" Waiting 0:42 ", " ждёт вас 0:42 "),
                t.role_fg_bold(Role::Danger),
            )),
            bottom_right: Some(Line::styled(
                l.tr(
                    " Enter agent | Ctrl+] Desk ",
                    " Enter в агента | Ctrl+] к пульту ",
                ),
                t.dim(),
            )),
            border_style: t.role_fg(Role::Iris),
            bg: t.base(),
            rounded: true,
            focused: true,
            inset_x: 1,
        },
        t,
        b,
    )
    .inner;
    for (i, s) in [
        (
            1,
            l.tr(
                "> Add retries with exponential backoff and tests",
                "> Добавь повторные попытки с экспоненциальной задержкой и тесты",
            ),
        ),
        (4, "Read src/auth/client.rs (212 lines)"),
        (5, "Update src/auth/retry.rs"),
        (9, "88  pub fn backoff(attempt: u32) -> Duration {"),
        (
            10,
            "89      Duration::from_millis(100 * 2u64.pow(attempt.min(6)))",
        ),
        (11, "90  }"),
    ] {
        if i < inner.height {
            b.set_stringn(inner.x, inner.y + i, s, inner.width as usize, t.key_desc());
        }
    }
    if inner.height >= 10 {
        let command = Panel::paint(
            Rect::new(inner.x, inner.bottom() - 9, inner.width.min(62), 9),
            "Bash command",
            true,
            t,
            b,
        );
        for (i, line) in [
            "cargo test -p auth retry",
            "Run the retry tests in the auth crate",
            "",
            "Do you want to proceed?",
            "> 1. Yes",
            "  2. Yes, and do not ask again for cargo test",
            "  3. No, and tell the agent what to do",
        ]
        .into_iter()
        .enumerate()
        {
            if i < command.height as usize {
                b.set_stringn(
                    command.x,
                    command.y + i as u16,
                    line,
                    command.width as usize,
                    t.key_desc(),
                );
            }
        }
    }
    let segments = [
        ("auth-retry", Role::Text),
        (l.tr("Waiting 0:42", "ждёт вас 0:42"), Role::Danger),
        ("feat/auth-retry", Role::Subtext),
        ("+142 / 37", Role::Success),
        if paused {
            (
                if ascii {
                    l.tr("|| automation paused", "|| автоматика на паузе")
                } else {
                    l.tr("‖ automation paused", "‖ автоматика на паузе")
                },
                Role::Warning,
            )
        } else {
            (l.tr("9 files", "9 файлов"), Role::Subtext)
        },
        (l.tr("Context 38%", "контекст 38%"), Role::Subtext),
        ("$0.84", Role::Subtext),
    ]
    .map(|(text, role)| StatusSegmentStyled {
        text: text.into(),
        role: Some(role),
        bold: false,
    });
    let mut segments = Vec::from(segments);
    if paused {
        segments.pop();
        if w < 72 {
            segments.drain(1..4);
        }
    }
    draw_agents_status(
        Rect::new(0, h - 2, w, 1),
        &segments,
        Some(&ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        }),
        t,
        b,
    );
    draw_agents_fkeys(
        Rect::new(0, h - 1, w, 1),
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("New", "Новый")),
            ("F3", l.tr("Changes", "Изменения")),
            ("F4", l.tr("Inspector", "Инспектор")),
            ("F5", l.tr("Send", "Отправить")),
            ("F6", l.tr("Pocket", "Карман")),
            ("F7", l.tr("Find", "Найти")),
            ("F8", l.tr("Interrupt", "Прервать")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        b,
    );
}
#[test]
fn export_confirmations() -> anyhow::Result<()> {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("vibevm");
    std::fs::create_dir_all(&root)?;
    for (w, h, l, tier) in [
        (120, 36, UiLang::Ru, Tier::T3),
        (120, 36, UiLang::En, Tier::T3),
        (120, 36, UiLang::Ru, Tier::T0),
        (64, 24, UiLang::Ru, Tier::T3),
    ] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, root.clone(), None, true);
        app.lang = l;
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        for paused in [false, true] {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            let t = &app.theme;
            b.set_style(b.area, t.base());
            backdrop(&mut b, t, l, paused);
            let row = |glyph: &str, name: &str, detail: &str, status: &str, role| DangerRow {
                glyph: glyph.into(),
                name: name.into(),
                detail: detail.into(),
                status: status.into(),
                glyph_role: role,
                status_role: role,
            };
            let (name, m, state, tone) = if paused {
                let rows = vec![
                    row(
                        "⊘",
                        "nightly-review",
                        l.tr("daily 14:30", "каждый день 14:30"),
                        "claude",
                        Role::Muted,
                    ),
                    row(
                        "⊘",
                        "deps-scan",
                        l.tr("hourly", "каждый час"),
                        "codex",
                        Role::Muted,
                    ),
                    row(
                        "⊘",
                        "docs-lint",
                        l.tr("on push to main", "при пуше в main"),
                        "opencode",
                        Role::Muted,
                    ),
                ];
                (
                    "08-confirm-resume",
                    overlays::resume(
                        l,
                        true,
                        l.tr("high load", "высокая нагрузка"),
                        3,
                        Some("14:20"),
                        rows,
                        l.tr(
                            "Next: deps-scan at 16:00, nightly-review tomorrow.",
                            "Дальше — по расписанию: deps-scan в 16:00, nightly-review завтра.",
                        ),
                    ),
                    DangerModalState::normal(),
                    ConfirmTone::Normal,
                )
            } else {
                let rows = vec![
                    row(
                        "◆",
                        "auth-retry",
                        "claude",
                        l.tr("waiting 0:42", "ждёт вас 0:42"),
                        Role::Danger,
                    ),
                    row(
                        "⠹",
                        "migrate-db",
                        "opencode",
                        l.tr("working 5:21", "работает 5:21"),
                        Role::Foam,
                    ),
                    row(
                        "⠼",
                        "bench-x",
                        "codex",
                        l.tr("working 1:02", "работает 1:02"),
                        Role::Foam,
                    ),
                ];
                (
                    "05-confirm-quit",
                    overlays::stop(
                        l,
                        l.tr("Quit and stop agents?", "Выйти и остановить агентов?"),
                        l.tr("Quit and stop", "Выйти и остановить"),
                        false,
                        rows,
                        2,
                        true,
                        false,
                    ),
                    DangerModalState::new(),
                    ConfirmTone::Danger,
                )
            };
            overlays::show(Rect::new(0, 0, w, h - 2), &mut b, t, l, m, &state, tone);
            app.draw_chrome(Rect::new(0, 0, w, app.chrome_height_for(w)), &mut b);
            let locale = l.tr("en", "ru");
            std::fs::write(
                dir.join(format!("{name}-{locale}-{tier:?}-{w}x{h}.ansi")),
                ansi(&b),
            )?;
        }
    }
    Ok(())
}
pub(super) fn ansi(buf: &Buffer) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                for (prefix, color) in [(38, cell.fg), (48, cell.bg)] {
                    if let Some(hex) = color.to_string().strip_prefix("#") {
                        let [r, g, b] =
                            [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
                        write!(text, "\x1b[{prefix};2;{r};{g};{b}m").unwrap();
                    }
                }
                for (name, _) in cell.modifier.iter_names() {
                    let n = match name {
                        "BOLD" => 1,
                        "DIM" => 2,
                        "ITALIC" => 3,
                        "UNDERLINED" => 4,
                        "REVERSED" => 7,
                        _ => continue,
                    };
                    write!(text, "\x1b[{n}m").unwrap();
                }
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}
