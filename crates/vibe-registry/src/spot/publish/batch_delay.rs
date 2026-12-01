//! Bounded inter-package pacing; server-requested waits are handled by the transport.
use crate::spot::progress::{self, Phase};
use std::time::Duration;

const MAX_MS: u64 = 60_000;

fn sample(min: u64, max: u64, mut next: impl FnMut() -> u64) -> u64 {
    let hi = max.min(MAX_MS);
    let lo = min.min(hi);
    if lo == hi {
        return lo;
    }
    let span = hi - lo + 1;
    // Reject the incomplete bucket instead of biasing small delays with `%`.
    let threshold = span.wrapping_neg() % span;
    loop {
        let n = next();
        if n >= threshold {
            return lo + n % span;
        }
    }
}

pub(super) fn pause(
    min: u64,
    max: u64,
    next_index: usize,
    total: usize,
    sleep: &mut impl FnMut(Duration),
) {
    if max == 0 || !(2..=total).contains(&next_index) {
        return;
    }
    let millis = sample(min, max, || getrandom::u64().unwrap_or(u64::MAX));
    progress::emit(Phase::BatchDelay {
        millis,
        next_index,
        total,
    });
    sleep(Duration::from_millis(millis));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    #[test]
    fn inclusive_bounds_rejection_and_caps() {
        let mut values = [0, 3, 4, 5].into_iter();
        let mut next = || values.next().unwrap();
        assert_eq!(sample(10, 12, &mut next), 10);
        assert_eq!(sample(10, 12, &mut next), 11);
        assert_eq!(sample(10, 12, &mut next), 12);
        assert_eq!(sample(u64::MAX, u64::MAX, || 0), MAX_MS);
        assert_eq!(sample(500, 400, || 0), 400);
    }
    #[test]
    fn only_pauses_between_items_and_reports_actual_duration() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let copy = events.clone();
        let _scope = progress::scope(Arc::new(move |e| copy.lock().unwrap().push(e)));
        let mut delays = Vec::new();
        let mut sleep = |d| delays.push(d);
        for i in 1..=4 {
            pause(100, 300, i, 3, &mut sleep);
        }
        pause(100, 0, 2, 3, &mut sleep);
        assert_eq!(delays.len(), 2);
        for (i, d) in delays.into_iter().enumerate() {
            let ms = d.as_millis() as u64;
            assert!((100..=300).contains(&ms));
            assert_eq!(
                events.lock().unwrap()[i],
                Phase::BatchDelay {
                    millis: ms,
                    next_index: i + 2,
                    total: 3
                }
            );
        }
    }
}
