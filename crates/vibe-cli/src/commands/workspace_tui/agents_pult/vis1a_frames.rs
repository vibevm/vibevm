#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::{
    theme::PaletteName,
    ui::{
        DangerModalState,
        danger_modal_rich::{ConfirmTone, DangerRow},
    },
};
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
        vis1b_pult_frames::populate(&mut app, false, tier == Tier::T0);
        for paused in [false, true] {
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));
            vis1b_pult_frames::backdrop(&mut app, &mut b, paused);
            let t = &app.theme;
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
                    text.push_str(&color_sgr(prefix, color));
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

pub(super) fn color_sgr(prefix: u8, color: ratatui_core::style::Color) -> String {
    use ratatui_core::style::Color::*;
    let index = match color {
        Reset => return String::new(),
        Rgb(r, g, b) => return format!("\x1b[{prefix};2;{r};{g};{b}m"),
        Indexed(n) => n,
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
    };
    format!("\x1b[{prefix};5;{index}m")
}

#[test]
fn ansi_preserves_named_indexed_rgb_and_plain_colors() {
    use ratatui_core::style::Color;
    for (color, expected) in [
        (Color::Yellow, "\x1b[38;5;3m"),
        (Color::Indexed(144), "\x1b[38;5;144m"),
        (Color::Rgb(12, 34, 56), "\x1b[38;2;12;34;56m"),
        (Color::Reset, ""),
    ] {
        assert_eq!(color_sgr(38, color), expected);
    }
}

#[test]
fn pult_permission_and_syntax_use_theme_ink() {
    let tmp = tempfile::tempdir().unwrap();
    for tier in [Tier::T3, Tier::T0] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        app.lang = UiLang::Ru;
        vis1b_pult_frames::populate(&mut app, false, tier == Tier::T0);
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        vis1b_pult_frames::backdrop(&mut app, &mut b, false);
        if tier == Tier::T0 {
            let output = ansi(&b);
            assert!(!output.contains("\x1b[38;") && !output.contains("\x1b[48;"));
            continue;
        }
        for (needle, role) in [
            ("╭ Bash command", Role::Gold),
            ("cargo test -p auth retry", Role::Text),
            ("Run the retry tests", Role::Muted),
            ("Do you want to proceed?", Role::Text),
            ("❯ 1. Yes", Role::Foam),
            ("2. Yes, and", Role::Subtext),
            ("pub fn", Role::VibeOrange),
            ("fn backoff", Role::Iris),
            ("backoff(attempt", Role::Foam),
            ("u32)", Role::Gold),
            ("100 *", Role::Rose),
        ] {
            let (y, x) = b
                .content
                .chunks_exact(120)
                .enumerate()
                .find_map(|(y, row)| {
                    let text: String = row.iter().map(|c| c.symbol()).collect();
                    text.find(needle)
                        .map(|pos| (y, text[..pos].chars().count()))
                })
                .unwrap_or_else(|| panic!("missing {needle}"));
            assert_eq!(
                Some(b[(x as u16, y as u16)].fg),
                app.theme.role_fg(role).fg,
                "{needle}"
            );
        }
    }
}
