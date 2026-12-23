#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#navigation"
);
use super::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use vibe_agents::{
    AgentId, StatusSnapshot,
    attention::{ActivityMarksStore, BadgeSummary, SetScope, waiting_order},
};
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Direction {
    Forward,
    Backward,
}
pub(crate) fn direction(key: KeyEvent, tab_digits_enabled: bool) -> Option<Direction> {
    if !tab_digits_enabled
        || key.kind == KeyEventKind::Release
        || !(key.modifiers - KeyModifiers::SHIFT).is_empty()
    {
        return None;
    }
    match key.code {
        KeyCode::Char('~' | 'Ё') => Some(Direction::Backward),
        KeyCode::Char('`' | 'ё') => Some(if key.modifiers.contains(KeyModifiers::SHIFT) {
            Direction::Backward
        } else {
            Direction::Forward
        }),
        _ => None,
    }
}
/// Ribbon and keyboard share this operation. Err is a status notice only.
pub(crate) fn next_waiting(
    snapshot: &StatusSnapshot,
    scope: Option<&SetScope>,
    current: Option<&AgentId>,
    step: Direction,
    lang: UiLang,
) -> Result<AgentId, String> {
    let order = waiting_order(snapshot, scope);
    let n = order.len();
    if n == 0 {
        if scope.is_some() {
            let outside = BadgeSummary::compute(snapshot, &ActivityMarksStore::default(), scope, 0)
                .outside_set_waiting;
            return Err(format!(
                "{}: {outside}",
                lang.tr(
                    "None waiting in set · outside set",
                    "В подборке никто не ждёт · вне подборки"
                )
            ));
        }
        return Err(lang.tr("No agents waiting", "Никто не ждёт").into());
    }
    let at = order.iter().position(|id| Some(id) == current);
    let idx = match step {
        Direction::Forward => at.map_or(0, |i| (i + 1) % n),
        Direction::Backward => (at.unwrap_or(0) + n - 1) % n,
    };
    Ok(order[idx].clone())
}
