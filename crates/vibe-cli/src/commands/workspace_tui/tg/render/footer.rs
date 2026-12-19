#![deny(unsafe_code)]
use super::*;
use ratatui_crossterm::crossterm::event::KeyCode;
use ui::system::hint_bar::{HintBar, HintEntry};

pub(super) fn draw_with_hits(
    state: &TgState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut ui::hit_map::HitMap,
) {
    let mut actions = Vec::new();
    for (i, part) in state
        .context_text(lang)
        .split(" · ")
        .chain(state.global_text(lang).split(" · "))
        .enumerate()
    {
        let Some((token, label)) = part.split_once(' ') else {
            continue;
        };
        let code = match token {
            "Enter" => KeyCode::Enter,
            "Space" | "Пробел" => KeyCode::Char(' '),
            "Tab" => KeyCode::Tab,
            "F1" => KeyCode::F(1),
            "a/F2" => KeyCode::F(2),
            _ => KeyCode::Char(token.chars().next().unwrap()),
        };
        let Some(event) = state.chip_key(code) else {
            continue;
        };
        let live = state.legend(part);
        let key = live.strip_suffix(label).unwrap_or(token).trim().to_owned();
        if actions.iter().any(|(k, _, _, _, _)| k == &key) {
            continue;
        }
        let rank = if let Some(n) = key
            .rsplit('/')
            .next()
            .and_then(|k| k.strip_prefix('F'))
            .and_then(|n| n.parse::<u8>().ok())
        {
            10u8.saturating_add(n)
        } else if i < 4 {
            0
        } else if token == "/" {
            1
        } else {
            100
        };
        actions.push((key, label, event, rank, token == "?"));
    }
    let entries = actions
        .iter()
        .map(|(key, label, _, priority, is_help)| HintEntry {
            key,
            label,
            priority: *priority,
            is_help: *is_help,
        })
        .collect::<Vec<_>>();
    for hint in HintBar::paint(area, &entries, false, theme, buf) {
        let event = actions[hint.original_index].2;
        hits.push(
            Rect::new(hint.x, area.y, hint.width, 1),
            ui::hit_map::HitTarget::Key(event.code, event.modifiers),
        );
    }
}
