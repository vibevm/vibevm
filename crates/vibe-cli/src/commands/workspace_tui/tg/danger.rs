use super::actions::PendingAction;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{DangerModal, DangerModalState},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};

pub(super) fn draw(
    action: &PendingAction,
    state: &DangerModalState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    draw_impl(action, state, area, buf, theme, lang, None);
}
pub(super) fn draw_with_hits(
    action: &PendingAction,
    state: &DangerModalState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    draw_impl(action, state, area, buf, theme, lang, Some(hits));
}
fn draw_impl(
    action: &PendingAction,
    state: &DangerModalState,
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
    let modal = DangerModal::new(
        headline,
        summary,
        lang.tr("No is selected by default", "По умолчанию выбрано Нет"),
        lang,
    );
    if let Some(hits) = hits {
        modal.render_with_hits(area, buf, theme, state, hits);
    } else {
        modal.render(area, buf, theme, state);
    }
}
