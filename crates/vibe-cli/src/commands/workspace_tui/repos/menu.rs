#![deny(unsafe_code)]
use std::collections::BTreeMap;

use super::surface::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent};

use super::{ReposState, actions::ActionKind};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};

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
    let Some(selection) = state.menu_selection else {
        return;
    };
    let target = state.action_target();
    let keys = ActionKind::ALL.map(|kind| state.menu_label(kind));
    let copy = state.shortcut("copy", "F5");
    let mut items: Vec<_> = ActionKind::ALL
        .iter()
        .enumerate()
        .map(|(i, k)| MenuItem {
            label: k.label(lang),
            key: &keys[i],
            active: i == selection,
            group: None,
            danger: matches!(
                k,
                ActionKind::Forget
                    | ActionKind::DeleteRemote
                    | ActionKind::RemoveVersion
                    | ActionKind::DeleteMessages
            ),
        })
        .collect();
    items.push(MenuItem {
        label: lang.tr("Dual-pane copy / Cherry-pick", "Две панели / Копирование"),
        key: &copy,
        active: selection == items.len(),
        group: None,
        danger: false,
    });
    let mut modal = spec(ModalKind::Menu, lang.tr("Actions", "Действия"), 72);
    let lengths: Vec<_> = items
        .iter()
        .map(|item| {
            ratatui_core::text::Line::raw(item.label).width()
                + usize::from(item.danger) * 2
                + ratatui_core::text::Line::raw(item.key).width()
                + 2
                + usize::from(
                    item.active && theme.tier() == crate::commands::tree::tui::theme::Tier::T0,
                )
        })
        .collect();
    modal.blocks.push(ModalBlock::MenuItems(items));
    modal.hint_entries = vec![
        hint("Enter", lang.tr("Select", "Выбрать")),
        hint("Esc", lang.tr("Close", "Закрыть")),
    ];
    if ActionKind::ALL
        .get(selection)
        .is_some_and(|k| !k.available(&target))
    {
        modal.hint_entries.remove(0);
        modal.blocks.insert(
            0,
            ModalBlock::Note(lang.tr("Unavailable for this target", "Недоступно для этой цели")),
        );
    }
    let layout = Modal::paint(area, &modal, theme, buf);
    hits.push(area, HitTarget::Key(KeyCode::Esc, KeyModifiers::NONE));
    hits.block(layout.outer);
    for (i, rect) in layout.items {
        if ActionKind::ALL
            .get(i)
            .is_some_and(|k| !k.available(&target))
        {
            buf.set_style(rect, theme.context_muted());
            continue;
        }
        if lengths[i] <= rect.width.into() {
            hits.push(rect, HitTarget::RepoMenu(i));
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
