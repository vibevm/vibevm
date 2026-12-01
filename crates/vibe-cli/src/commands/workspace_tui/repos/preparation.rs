use super::{
    ReposState,
    actions::{ActionKind, ActionTarget},
    forms::Form,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
use std::sync::mpsc::{self, Receiver, TryRecvError};

type Prepared = anyhow::Result<ActionTarget>;
pub(super) struct Preparation {
    rx: Receiver<Prepared>,
    lang: UiLang,
    failed: bool,
}
pub(super) fn start(state: &mut ReposState, mut target: ActionTarget, lang: UiLang) {
    let (tx, rx) = mpsc::channel();
    let offline = state.offline;
    state.preparation = Some(Preparation {
        rx,
        lang,
        failed: false,
    });
    std::thread::spawn(move || {
        let result = super::executor::prepare_delete_target(&mut target, offline).map(|title| {
            target.channel = title;
            target
        });
        let _ = tx.send(result);
    });
}
pub(super) fn poll(state: &mut ReposState) -> bool {
    let Some(preparation) = &mut state.preparation else {
        return false;
    };
    if preparation.failed {
        return false;
    }
    let result = match preparation.rx.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return false,
        Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("lookup ended")),
    };
    match result {
        Ok(target) if target.peer_id.as_deref().is_some_and(|p| !p.is_empty()) => {
            let lang = preparation.lang;
            state.preparation = None;
            state.form = Some(Form::new(ActionKind::DeleteRemote, target, lang));
        }
        _ => preparation.failed = true,
    }
    true
}
pub(super) fn draw(state: &ReposState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let Some(preparation) = &state.preparation else {
        return;
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Resolve deletion target ", " Проверка цели удаления "),
            theme.title(),
        ),
        area.width.min(76),
        area.height.min(7),
        theme,
    );
    let message = if preparation.failed {
        lang.tr(
            "Could not verify target; nothing was deleted. Esc: close",
            "Не удалось проверить цель; ничего не удалено. Esc: закрыть",
        )
    } else {
        lang.tr(
            "Resolving Telegram channel (read-only)… Esc: cancel",
            "Проверяем канал Telegram (только чтение)… Esc: отмена",
        )
    };
    if inner.height > 0 {
        buf.set_stringn(
            inner.x,
            inner.y,
            message,
            inner.width as usize,
            theme.text(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    #[test]
    fn dismissed_lookup_cannot_open_form_or_submit() {
        let mut state = ReposState::new(std::path::PathBuf::new(), None, true);
        let (tx, rx) = mpsc::channel();
        state.preparation = Some(Preparation {
            rx,
            lang: UiLang::En,
            failed: false,
        });
        assert!(state.captures_keys());
        state.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), UiLang::En);
        assert!(
            tx.send(Ok(ActionTarget {
                peer_id: Some("peer".into()),
                ..Default::default()
            }))
            .is_err()
        );
        poll(&mut state);
        assert!(state.form.is_none());
        assert!(state.action.is_none());
    }
    #[test]
    fn resolved_target_still_requires_explicit_approval() {
        let mut state = ReposState::new(std::path::PathBuf::new(), None, true);
        let (tx, rx) = mpsc::channel();
        state.preparation = Some(Preparation {
            rx,
            lang: UiLang::En,
            failed: false,
        });
        assert!(
            tx.send(Ok(ActionTarget {
                repo: "catalog".into(),
                channel: "Resolved title".into(),
                peer_id: Some("peer".into()),
                ..Default::default()
            }))
            .is_ok()
        );
        assert!(poll(&mut state));
        assert!(state.form.is_some());
        assert!(state.action.is_none());
        state.handle(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            UiLang::En,
        );
        assert!(state.form.is_none());
        assert!(state.action.is_none());
    }
    #[test]
    fn failed_lookup_is_closed_to_execution_and_masks_error() {
        let mut state = ReposState::new(std::path::PathBuf::new(), None, true);
        let (tx, rx) = mpsc::channel();
        state.preparation = Some(Preparation {
            rx,
            lang: UiLang::En,
            failed: false,
        });
        assert!(tx.send(Err(anyhow::anyhow!("secret token"))).is_ok());
        assert!(poll(&mut state));
        assert!(state.preparation.as_ref().unwrap().failed);
        assert!(state.form.is_none());
        assert!(state.action.is_none());
    }
}
