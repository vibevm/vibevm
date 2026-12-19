#![deny(unsafe_code)]
use super::actions::PendingAction;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            DangerModalState,
            hit_map::{HitMap, HitTarget},
            system::{hint_bar::HintEntry, modal::*},
        },
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};

use crate::commands::tree::tui::ui::DangerOutcome;
use std::sync::atomic::{AtomicU64, Ordering};

// Bind each M1 button to the prompt that painted it, not to the current selection.
pub(super) struct Prompt {
    pub(super) keyboard: DangerModalState,
    prompt: u64,
}
impl Prompt {
    pub(super) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1 << 63);
        Self {
            keyboard: DangerModalState::new(),
            prompt: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }
    pub(super) fn mouse_action(&self, prompt: u64, approve: bool) -> DangerOutcome {
        if self.prompt != prompt {
            DangerOutcome::Pending
        } else if approve {
            DangerOutcome::Confirmed
        } else {
            DangerOutcome::Cancelled
        }
    }
}
pub(super) fn draw_impl(
    action: &PendingAction,
    state: &Prompt,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: Option<&mut crate::commands::tree::tui::ui::hit_map::HitMap>,
) {
    let (headline, summary) = match action {
        PendingAction::Remove {
            account,
            replacement,
            ..
        }
        | PendingAction::Revoke {
            account,
            replacement,
            ..
        } => {
            let remote = matches!(action, PendingAction::Revoke { .. });
            (
                if remote {
                    lang.tr("Revoke Telegram session", "Отозвать сессию Telegram")
                } else {
                    lang.tr("Remove local account", "Удалить локальный аккаунт")
                },
                vec![
                    format!(
                        "{}: {}",
                        lang.tr("Account", "Аккаунт"),
                        super::data::label(account)
                    ),
                    if remote {
                        lang.tr(
                            "Revokes this session remotely and removes local credentials",
                            "Отзовёт эту сессию в Telegram и удалит локальные данные",
                        )
                        .into()
                    } else {
                        lang.tr("Local session and account configuration only; remote session is retained", "Только локальная сессия и настройки; удалённая сессия сохранится").into()
                    },
                    format!(
                        "{}: {}",
                        lang.tr("Replacement default", "Новая основная"),
                        if replacement.is_empty() {
                            lang.tr("None", "Нет").into()
                        } else {
                            super::data::label(replacement)
                        }
                    ),
                ],
            )
        }
        PendingAction::Clear { .. } => (
            lang.tr("Clear cache", "Очистить кэш"),
            vec![
                lang.tr(
                    "Target: all local Telegram cache entries",
                    "Цель: весь локальный кэш Telegram",
                )
                .into(),
                lang.tr(
                    "Cached downloads only; remote messages and account sessions are retained",
                    "Только загруженный кэш; сообщения и сессии аккаунтов сохранятся",
                )
                .into(),
            ],
        ),
        PendingAction::StopAll { .. } => (
            lang.tr("Stop all daemons", "Остановить все демоны"),
            vec![
                lang.tr(
                    "Target: all local Telegram daemons, across all accounts",
                    "Цель: все локальные демоны Telegram всех аккаунтов",
                )
                .into(),
                lang.tr(
                    "Interrupts active transfers; does not revoke sessions",
                    "Прервёт передачи; сессии не отзываются",
                )
                .into(),
            ],
        ),
        _ => return,
    };
    paint((headline, &summary), state, area, buf, theme, lang, hits);
}
pub(super) fn paint(
    (headline, summary): (&str, &[String]),
    state: &Prompt,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: Option<&mut HitMap>,
) {
    let mut blocks = vec![ModalBlock::Warning(
        lang.tr("DANGER ZONE", "ЗОНА ПОВЫШЕННОЙ ОПАСНОСТИ"),
    )];
    blocks.extend(summary.iter().map(|line| ModalBlock::Paragraph(line)));
    let cancel = lang.tr("Cancel", "Отмена");
    let layout = Modal::paint(
        area,
        &ModalSpec {
            kind: ModalKind::Danger,
            title: headline,
            blocks,
            buttons: vec![
                ModalButton {
                    label: cancel,
                    destructive: false,
                    enabled: true,
                },
                ModalButton {
                    label: headline,
                    destructive: true,
                    enabled: true,
                },
            ],
            focused_button: usize::from(state.keyboard.confirmed_selected),
            max_width: 90,
            max_height: area.height,
            hint_entries: vec![
                HintEntry {
                    key: "Esc",
                    label: cancel,
                    priority: 0,
                    is_help: false,
                },
                HintEntry {
                    key: "Enter",
                    label: if state.keyboard.confirmed_selected {
                        headline
                    } else {
                        cancel
                    },
                    priority: 1,
                    is_help: false,
                },
            ],
        },
        theme,
        buf,
    );
    if let Some(hits) = hits {
        for (i, rect) in layout.buttons.into_iter().enumerate() {
            if !rect.is_empty() {
                hits.push(
                    rect,
                    HitTarget::Danger {
                        prompt: state.prompt,
                        approve: i == 1,
                    },
                );
            }
        }
    }
}
