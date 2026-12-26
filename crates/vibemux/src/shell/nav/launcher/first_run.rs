#![deny(unsafe_code)]
use super::{Hit, Launcher, Paint, gallery, width};
use vibe_tui_kit::theme::palette::*;

pub(in crate::shell::nav::launcher) fn draw(
    app: &Launcher,
    p: &mut Paint,
    hits: &[Hit],
    selected: usize,
) {
    let l = p.l;
    p.text(3, 7, l.tr("Favorites", "Избранное"), FAINT, CARD, true);
    p.text(3, 11, l.tr("Recent", "Недавние"), FAINT, CARD, true);
    p.text(
        57,
        8,
        l.tr("+ add", "+ добавить"),
        TXT,
        if selected + 1 == hits.len() {
            SEL
        } else {
            CARD
        },
        true,
    );
    let x = p.text(
        57,
        9,
        l.tr(
            "Choose an app below and press ",
            "Выберите программу ниже и нажмите ",
        ),
        DIM,
        CARD,
        false,
    );
    p.text(x, 9, " P ", BG, ACC, true);
    p.text(
        57,
        10,
        l.tr(
            "— it will appear here first at launch.",
            "— она встанет сюда и будет первой в запуске.",
        ),
        DIM,
        CARD,
        false,
    );
    for (local, y, title) in [
        (false, 14, l.tr("Found on system", "В системе")),
        (
            true,
            21,
            l.tr("Installed with vibe", "Установлено через vibe"),
        ),
    ] {
        let rows: Vec<_> = hits
            .iter()
            .enumerate()
            .filter(|(_, r)| r.local == local && r.intent != super::Intent::AddFavorite)
            .collect();
        let x = p.text(3, y, title, FAINT, CARD, true);
        let n = rows.len();
        let suffix = if local || app.show_all {
            ""
        } else if l == vibe_tui_kit::UiLang::Ru {
            gallery::plural(
                n,
                " терминальная программа",
                " терминальные программы",
                " терминальных программ",
            )
        } else {
            if n == 1 {
                " terminal app"
            } else {
                " terminal apps"
            }
        };
        p.text(
            x + if local { 2 } else { 1 },
            y,
            &format!("· {n}{suffix}"),
            DIM,
            CARD,
            false,
        );
        let cols = gallery::columns(p.w);
        let offset = rows
            .iter()
            .position(|(i, _)| *i == selected)
            .unwrap_or_default()
            / cols
            * cols;
        for (col, (i, r)) in rows.into_iter().skip(offset).take(cols).enumerate() {
            let rect = gallery::tile_rect(col as u16, y);
            let bg = if i == selected { SEL } else { CARD2 };
            p.panel(rect, if i == selected { ACC } else { FAINT }, bg);
            let (ink, role) = match r.label.to_ascii_lowercase().as_str() {
                "htop" | "top" | "btop" => (BLUE, l.tr("processes", "процессы")),
                "tig" | "gitui" => (ORANGE, "git"),
                "vim" | "nvim" | "nano" => (GREEN, l.tr("editor", "редактор")),
                "less" | "more" => (AMBER, l.tr("viewer", "просмотр")),
                _ => (TEAL, r.kind),
            };
            let icon = r.label.chars().next().unwrap_or('$');
            p.text(rect.x + 4, y + 2, &format!(" {icon} "), BG, ink, true);
            for (dy, text, fg) in [
                (3, r.label.as_str(), TXT),
                (
                    4,
                    if local { "◆ vibe" } else { role },
                    if local { ACC } else { DIM },
                ),
            ] {
                let left = rect.x + (12 - width(text).min(10)) / 2;
                p.clip(left, y + dy, text, 10, fg, bg, dy == 3);
            }
        }
        if local && n <= 3 {
            let left = 5 + n.max(1) as u16 * 13;
            let x = p.text(
                left,
                23,
                l.tr("More apps — ", "Больше программ — "),
                DIM,
                CARD,
                false,
            );
            p.text(
                x,
                23,
                l.tr("vibe add <name>", "vibe add <имя>"),
                TEAL,
                CARD,
                false,
            );
            p.text(
                left,
                24,
                l.tr(
                    "They appear here with versions and updates.",
                    "появятся здесь сами, с версией и обновлениями.",
                ),
                DIM,
                CARD,
                false,
            );
        }
    }
    let count = app.entries.iter().filter(|e| e.path_command()).count();
    let mut line = path_summary(l, count);
    if !app.show_all && app.hidden_graphical > 0 {
        line += l.tr(
            " · Graphical apps hidden",
            " · Графические приложения скрыты",
        );
        if app.hidden_graphical > 0 {
            line += &format!(" ({})", app.hidden_graphical);
        }
    }
    let toggle = app.toggle_label(l);
    let end = p.clip(
        3,
        28,
        &line,
        p.w.saturating_sub(width(toggle) + 7),
        FAINT,
        CARD,
        false,
    );
    if hits.len() == 1 {
        p.text(3, 29, toggle, TEAL, CARD, false);
    } else {
        p.text(end, 28, " · ", FAINT, CARD, false);
        p.text(end + 3, 28, toggle, TEAL, CARD, false);
    }
}

#[test]
fn first_launch_in_both_languages() {
    use crate::shell::nav::search::{Scope, Search};
    use vibe_tui_kit::{UiLang, UiTier};
    for l in [UiLang::Ru, UiLang::En] {
        let mut search = Search::default();
        search.set(Scope::Launch, "", &[], l);
        let layer = search.surface(120, 36, UiTier::T3, l);
        let text: String = layer.cells.content.iter().map(|c| c.symbol()).collect();
        for label in [
            l.tr("Favorites", "Избранное"),
            l.tr("Recent", "Недавние"),
            l.tr("Found on system", "В системе"),
            l.tr("Installed with vibe", "Установлено через vibe"),
            "vibe add",
            l.tr("open in new window", "открыть в новом окне"),
            l.tr("+ add", "+ добавить"),
        ] {
            assert!(text.contains(label), "{label}");
        }
    }
}

fn path_summary(l: vibe_tui_kit::UiLang, n: usize) -> String {
    if l == vibe_tui_kit::UiLang::En {
        let noun = if n == 1 { "command" } else { "commands" };
        return format!("{n} PATH {noun} — use search");
    }
    let mut grouped = n.to_string();
    let mut i = grouped.len();
    while i > 3 {
        i -= 3;
        grouped.insert(i, '\u{202f}');
    }
    let words = gallery::plural(
        n,
        "команда в PATH — находится поиском",
        "команды в PATH — находятся поиском",
        "команд в PATH — находятся поиском",
    );
    format!("{grouped} {words}")
}
#[test]
fn path_count_agreement() {
    use vibe_tui_kit::UiLang::*;
    for (n, ru) in [
        (1, "1 команда в PATH — находится поиском"),
        (2, "2 команды в PATH — находятся поиском"),
        (5, "5 команд в PATH — находятся поиском"),
        (11, "11 команд в PATH — находятся поиском"),
        (21, "21 команда в PATH — находится поиском"),
        (2321, "2\u{202f}321 команда в PATH — находится поиском"),
    ] {
        assert_eq!(path_summary(Ru, n), ru);
        assert_eq!(
            path_summary(En, n),
            format!(
                "{n} PATH command{} — use search",
                if n == 1 { "" } else { "s" }
            )
        );
    }
}
