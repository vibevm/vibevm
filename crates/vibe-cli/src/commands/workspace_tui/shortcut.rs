//! Standalone Shift taps on terminals reporting modifier press/release events.
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode, KeyEventKind, KeyModifiers, ModifierKeyCode,
};
use std::time::{Duration, Instant};
#[derive(Default)]
pub(super) struct DoubleShiftDetector {
    down: Option<ModifierKeyCode>,
    last: Option<Instant>,
}
impl DoubleShiftDetector {
    pub(super) fn observe(&mut self, event: &Event, now: Instant) -> bool {
        let Event::Key(key) = event else {
            *self = Self::default();
            return false;
        };
        let KeyCode::Modifier(which @ (ModifierKeyCode::LeftShift | ModifierKeyCode::RightShift)) =
            key.code
        else {
            *self = Self::default();
            return false;
        };
        if !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
            *self = Self::default();
            return false;
        }
        match key.kind {
            KeyEventKind::Press if self.down.is_none() => self.down = Some(which),
            KeyEventKind::Release if self.down == Some(which) => {
                self.down = None;
                if self
                    .last
                    .take()
                    .is_some_and(|t| now.saturating_duration_since(t) <= Duration::from_millis(400))
                {
                    return true;
                }
                self.last = Some(now);
            }
            KeyEventKind::Repeat => {}
            _ => *self = Default::default(),
        };
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_crossterm::crossterm::event::KeyEvent;
    fn shift(k: KeyEventKind) -> Event {
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::Modifier(ModifierKeyCode::LeftShift),
            KeyModifiers::SHIFT,
            k,
        ))
    }
    #[test]
    fn only_uninterrupted_pairs_within_window() {
        let t = Instant::now();
        let mut d = DoubleShiftDetector::default();
        let tap = |d: &mut DoubleShiftDetector, t| {
            assert!(!d.observe(&shift(KeyEventKind::Press), t));
            assert!(!d.observe(&shift(KeyEventKind::Repeat), t));
            d.observe(&shift(KeyEventKind::Release), t)
        };
        assert!(!tap(&mut d, t));
        assert!(tap(&mut d, t + Duration::from_millis(400)));
        assert!(!tap(&mut d, t));
        assert!(!tap(&mut d, t + Duration::from_millis(401)));
        d.observe(&shift(KeyEventKind::Press), t);
        d.observe(
            &Event::Key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT)),
            t,
        );
        assert!(!d.observe(&shift(KeyEventKind::Release), t));
        assert!(!tap(&mut d, t));
    }
}
