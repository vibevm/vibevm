use std::collections::BTreeMap;

use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};
use ratatui_widgets::paragraph::Paragraph;

use super::{ReposState, actions::ActionKind};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};

pub(super) fn start(state: &mut ReposState, kind: ActionKind, lang: UiLang) {
    let target = state.action_target();
    if !kind.available(&target) {
        return;
    }
    state.menu_selection = None;
    if kind == ActionKind::EditSettings {
        state.open_repo_card();
        if let Some(card) = &mut state.profile.repo_card {
            card.mode = super::repo_card::Mode::Edit;
        }
        return;
    }
    if kind == ActionKind::DeleteRemote && target.peer_id.as_deref().is_none_or(str::is_empty) {
        super::preparation::start(state, target, lang);
        return;
    }
    match kind {
        ActionKind::Gc => {
            state.action =
                Some(kind.pending(target, BTreeMap::from([("dry_run".into(), "true".into())])));
        }
        ActionKind::InfoAndLink | ActionKind::Toggle | ActionKind::Recover | ActionKind::Sync => {
            state.action = Some(kind.pending(target, BTreeMap::new()));
        }
        _ => state.open_action_form(kind, target, lang),
    }
}

pub(super) fn handle(state: &mut ReposState, key: KeyEvent, lang: UiLang) {
    let Some(selection) = state.menu_selection else {
        return;
    };
    let count = ActionKind::ALL.len() + 1;
    match key.code {
        KeyCode::Esc => state.menu_selection = None,
        KeyCode::Up if count > 0 => state.menu_selection = Some(selection.saturating_sub(1)),
        KeyCode::Down if count > 0 => state.menu_selection = Some((selection + 1).min(count - 1)),
        KeyCode::F(5) => state.open_cherry_pick(),
        KeyCode::Enter if selection == ActionKind::ALL.len() => state.open_cherry_pick(),
        KeyCode::Enter => {
            if let Some(kind) = ActionKind::ALL.get(selection).copied() {
                start(state, kind, lang);
            }
        }
        code => {
            if let Some(kind) = ActionKind::ALL
                .iter()
                .copied()
                .find(|k| k.shortcut() == code)
            {
                start(state, kind, lang);
            }
        }
    }
}

pub(super) fn draw(state: &ReposState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let Some(selection) = state.menu_selection else {
        return;
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(lang.tr(" Actions ", " Действия "), theme.title()),
        area.width.min(72),
        area.height.min(24),
        theme,
    );
    let target = state.action_target();
    let height = usize::from(inner.height);
    let start = selection.saturating_sub(height.saturating_sub(1));
    let mut lines: Vec<_> = ActionKind::ALL
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(i, kind)| {
            let shortcut = match kind.shortcut() {
                KeyCode::Char(' ') => "Space".to_owned(),
                KeyCode::Char(c) => c.to_string(),
                KeyCode::Delete => "Del".to_owned(),
                code => format!("{code:?}"),
            };
            let style = if !kind.available(&target) {
                theme.dim()
            } else if i == selection {
                theme.row_selection()
            } else {
                theme.text()
            };
            Line::styled(format!("{shortcut:>5}  {}", kind.label(lang)), style)
        })
        .collect();
    if ActionKind::ALL.len() >= start && lines.len() < height {
        lines.push(Line::styled(
            lang.tr(
                "   F5  Dual-pane copy / Cherry-pick",
                "   F5  Две панели / Копирование",
            ),
            if selection == ActionKind::ALL.len() {
                theme.row_selection()
            } else {
                theme.text()
            },
        ));
    }
    Paragraph::new(lines).render(inner, buf);
}

/// Record only visible, complete labels; disabled actions never become targets.
pub(super) fn draw_with_hits(
    state: &ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    use crate::commands::tree::tui::ui::hit_map::HitTarget;
    use ratatui_crossterm::crossterm::event::KeyModifiers;
    draw(state, area, buf, theme, lang);
    let Some(selection) = state.menu_selection else {
        return;
    };
    hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
    let width = area.width.min(72);
    let height = area.height.min(24);
    let popup = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    hits.block(popup);
    let inner = Rect::new(
        popup.x.saturating_add(1),
        popup.y.saturating_add(1),
        width.saturating_sub(2),
        height.saturating_sub(2),
    );
    let target = state.action_target();
    let start = selection.saturating_sub(usize::from(inner.height).saturating_sub(1));
    for (row, index) in (start..=ActionKind::ALL.len())
        .take(usize::from(inner.height))
        .enumerate()
    {
        let label = if let Some(kind) = ActionKind::ALL.get(index) {
            if !kind.available(&target) {
                continue;
            }
            let shortcut = match kind.shortcut() {
                KeyCode::Char(' ') => "Space".to_owned(),
                KeyCode::Char(c) => c.to_string(),
                KeyCode::Delete => "Del".to_owned(),
                code => format!("{code:?}"),
            };
            format!("{shortcut:>5}  {}", kind.label(lang))
        } else {
            lang.tr(
                "   F5  Dual-pane copy / Cherry-pick",
                "   F5  Две панели / Копирование",
            )
            .into()
        };
        let len = Line::raw(label).width() as u16;
        if len <= inner.width {
            hits.push(
                Rect::new(inner.x, inner.y + row as u16, len, 1),
                HitTarget::RepoMenu(index),
            );
        }
    }
}

impl ReposState {
    pub(crate) fn mouse_menu(&mut self, index: usize, lang: UiLang) {
        if self.menu_selection.is_none() {
            return;
        }
        if let Some(kind) = ActionKind::ALL.get(index).copied() {
            start(self, kind, lang);
        } else if index == ActionKind::ALL.len() {
            self.open_cherry_pick();
        }
    }
}
