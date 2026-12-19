#![deny(unsafe_code)]
//! Context-bound local mutations. Targets are pinned by hash before confirmation.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE");
use super::{Outcome, Row, TgState, TransportKind, actions::PendingAction};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            DangerOutcome,
            hit_map::HitMap,
            system::{
                form::FormField,
                hint_bar::{HintBar, HintEntry},
                modal::{Modal as Dialog, ModalBlock, ModalButton, ModalKind, ModalSpec},
            },
        },
    },
};
use anyhow::{Result, ensure};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use vibe_registry::spot::torrent::config::TorrentStore;

#[derive(PartialEq, Eq)]
pub enum Mutation {
    ToggleDht,
    ToggleUtp,
    ToggleUpnp,
    AddTracker(String),
    Pause { hash: String, paused: bool },
    Remove { hash: String, confirmed: bool },
}
#[derive(Default)]
pub(super) enum Modal {
    #[default]
    Closed,
    Tracker {
        value: String,
        invalid: bool,
    },
    Remove {
        hash: String,
        state: super::danger::Prompt,
    },
}
impl Modal {
    pub(super) fn active(&self) -> bool {
        !matches!(self, Self::Closed)
    }
    pub(super) fn mouse_danger(&mut self, prompt: u64, approve: bool) -> Option<PendingAction> {
        let Self::Remove { state, .. } = self else {
            return None;
        };
        let outcome = state.mouse_action(prompt, approve);
        self.finish(outcome)
    }
    fn finish(&mut self, outcome: DangerOutcome) -> Option<PendingAction> {
        match outcome {
            DangerOutcome::Pending => None,
            DangerOutcome::Cancelled => {
                *self = Self::Closed;
                None
            }
            DangerOutcome::Confirmed => {
                let Self::Remove { hash, .. } = std::mem::take(self) else {
                    return None;
                };
                Some(PendingAction::Torrent(Mutation::Remove {
                    hash,
                    confirmed: true,
                }))
            }
        }
    }
    pub(super) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        match self {
            Self::Closed => {}
            Self::Remove { hash, state } => {
                let impact = lang.tr(
                    "Removes the catalog entry and local seed payload / .torrent files. Remote data is retained.",
                    "Удалит запись каталога, локальные файлы раздачи и .torrent. Удалённые данные сохранятся.",
                );
                let title = lang.tr("Remove torrent", "Удалить торрент");
                let summary = [hash.clone(), impact.into()];
                super::danger::paint((title, &summary), state, area, buf, theme, lang, Some(hits));
            }
            Self::Tracker { value, invalid } => {
                let enabled = crate::commands::torrent_output::validate_tracker(value).is_ok();
                let submit = lang.tr("Add tracker", "Добавить трекер");
                let cancel = lang.tr("Cancel", "Отмена");
                let mut hints = vec![
                    HintEntry {
                        key: "Enter",
                        label: submit,
                        priority: 0,
                        is_help: false,
                    },
                    HintEntry {
                        key: "Esc",
                        label: cancel,
                        priority: 1,
                        is_help: false,
                    },
                ];
                HintBar::gate_submit(&mut hints, "Enter", enabled);
                let layout = Dialog::paint(
                    area,
                    &ModalSpec {
                        kind: ModalKind::Form,
                        title: submit,
                        blocks: vec![ModalBlock::Fields(vec![FormField {
                            label: lang.tr("Tracker URL", "URL трекера"),
                            value,
                            placeholder: "https://",
                            caption: Some(if *invalid {
                                lang.tr("Invalid tracker URL", "Некорректный URL трекера")
                            } else {
                                "http://, https://, udp://"
                            }),
                            focused: true,
                            enabled: true,
                        }])],
                        buttons: vec![
                            ModalButton {
                                label: cancel,
                                destructive: false,
                                enabled: true,
                            },
                            ModalButton {
                                label: submit,
                                destructive: false,
                                enabled,
                            },
                        ],
                        focused_button: 1,
                        max_width: 90,
                        max_height: area.height,
                        hint_entries: hints,
                    },
                    theme,
                    buf,
                );
                for (rect, key) in layout
                    .buttons
                    .into_iter()
                    .zip([KeyCode::Esc, KeyCode::Enter])
                {
                    if !rect.is_empty() {
                        hits.push(
                            rect,
                            crate::commands::tree::tui::ui::hit_map::HitTarget::Key(
                                key,
                                KeyModifiers::NONE,
                            ),
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn handle(state: &mut TgState, key: KeyEvent, _lang: UiLang) -> Option<Outcome> {
    if let Modal::Remove { state: danger, .. } = &mut state.torrent_modal {
        let outcome = danger.keyboard.handle_key(key);
        return Some(
            state
                .torrent_modal
                .finish(outcome)
                .map_or(Outcome::None, Outcome::Action),
        );
    }
    if let Modal::Tracker { value, invalid } = &mut state.torrent_modal {
        if key.kind != KeyEventKind::Press {
            return Some(Outcome::None);
        }
        match key.code {
            KeyCode::Esc => state.torrent_modal = Modal::Closed,
            KeyCode::Enter => {
                if crate::commands::torrent_output::validate_tracker(value).is_err() {
                    *invalid = true;
                } else {
                    let tracker = value.clone();
                    state.torrent_modal = Modal::Closed;
                    return Some(Outcome::Action(PendingAction::Torrent(
                        Mutation::AddTracker(tracker),
                    )));
                }
            }
            KeyCode::Backspace => {
                value.pop();
                *invalid = false;
            }
            KeyCode::Char(c)
                if !c.is_control()
                    && value.len() < 2048
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                value.push(c);
                *invalid = false;
            }
            _ => {}
        }
        return Some(Outcome::None);
    }
    // Never let provider shortcuts fall through into Telegram's action menu.
    if matches!(key.code, KeyCode::Char('a') | KeyCode::F(2)) {
        return Some(Outcome::None);
    }
    if key.kind != KeyEventKind::Press
        || key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return Some(Outcome::None);
    }
    let mutation = match (state.selected_node(), key.code) {
        (Some(Row::Provider(TransportKind::Torrent)), KeyCode::Char('d')) => {
            Some(Mutation::ToggleDht)
        }
        (Some(Row::Provider(TransportKind::Torrent)), KeyCode::Char('u')) => {
            Some(Mutation::ToggleUtp)
        }
        (Some(Row::Provider(TransportKind::Torrent)), KeyCode::Char('U')) => {
            Some(Mutation::ToggleUpnp)
        }
        (Some(Row::Provider(TransportKind::Torrent)), KeyCode::Char('t')) => {
            state.torrent_modal = Modal::Tracker {
                value: String::new(),
                invalid: false,
            };
            return Some(Outcome::None);
        }
        (Some(Row::TorrentItem(i)), KeyCode::Char('p' | 's' | 'x')) => {
            let entry = state.snapshot.torrent.entries.get(i)?;
            match key.code {
                KeyCode::Char('p') => Some(Mutation::Pause {
                    hash: entry.info_hash.clone(),
                    paused: !entry.paused,
                }),
                KeyCode::Char('s') => {
                    state.share = Some(super::super::share_modal::ShareModal::torrent(
                        &entry.info_hash,
                        &entry.magnet_uri,
                    ));
                    return Some(Outcome::None);
                }
                _ => {
                    state.torrent_modal = Modal::Remove {
                        hash: entry.info_hash.clone(),
                        state: super::danger::Prompt::new(),
                    };
                    return Some(Outcome::None);
                }
            }
        }
        _ => return None,
    };
    mutation.map(|m| Outcome::Action(PendingAction::Torrent(m)))
}

pub(super) fn execute(mutation: &Mutation, context: &crate::output::Context) -> Result<()> {
    let settings = crate::commands::secrets::admitted_settings()?;
    let store = TorrentStore::open(&settings)?;
    apply(&store, mutation)?;
    context.emit_json(&serde_json::json!({"torrent": {"updated": true}}))
}

pub(super) fn apply(store: &TorrentStore, mutation: &Mutation) -> Result<()> {
    match mutation {
        Mutation::Pause { hash, paused } => store.set_paused(hash, *paused),
        Mutation::Remove { hash, confirmed } => {
            ensure!(*confirmed, "confirmation required");
            ensure!(store.remove_entry(hash, true)?, "torrent no longer exists");
            Ok(())
        }
        other => {
            let mut settings = store.load_settings()?;
            match other {
                Mutation::ToggleDht => settings.dht_enabled = !settings.dht_enabled,
                Mutation::ToggleUtp => settings.utp_enabled = !settings.utp_enabled,
                Mutation::ToggleUpnp => settings.upnp_enabled = !settings.upnp_enabled,
                Mutation::AddTracker(url) => {
                    crate::commands::torrent_output::validate_tracker(url)?;
                    if !settings.default_trackers.contains(url) {
                        settings.default_trackers.push(url.clone());
                    }
                }
                _ => unreachable!(),
            }
            store.save_settings(&settings)
        }
    }
}
