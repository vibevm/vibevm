//! Sequential Telegram bunch pacing. Compound operations are never replayed.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-PUBLISH");
use std::time::Duration;

use super::{
    progress::{self, Phase},
    transport::{TelegramError, flood::retry_flood_wait},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacingPolicy {
    pub delay_min_ms: u64,
    pub delay_max_ms: u64,
    pub burst_every: usize,
}
impl Default for PacingPolicy {
    fn default() -> Self {
        Self {
            delay_min_ms: 1500,
            delay_max_ms: 3500,
            burst_every: 8,
        }
    }
}
impl PacingPolicy {
    pub fn new(delay_min_ms: u64, delay_max_ms: u64) -> Self {
        let hi = delay_max_ms.min(60_000);
        Self {
            delay_min_ms: delay_min_ms.min(hi),
            delay_max_ms: hi,
            ..Self::default()
        }
    }
    fn widen(&mut self) {
        // A caller's longer configured pause must never shrink on a flood.
        let widen = |n: u64| n.max(n.saturating_mul(3).div_ceil(2).min(15_000));
        self.delay_min_ms = widen(self.delay_min_ms);
        self.delay_max_ms = widen(self.delay_max_ms);
    }
}

/// Shared active policy and injected effects for one bunch.
pub struct BunchPacer<'a> {
    policy: PacingPolicy,
    sleep: &'a mut dyn FnMut(Duration),
    entropy: &'a mut dyn FnMut() -> u64,
}
impl<'a> BunchPacer<'a> {
    pub fn new(
        policy: PacingPolicy,
        sleep: &'a mut dyn FnMut(Duration),
        entropy: &'a mut dyn FnMut() -> u64,
    ) -> Self {
        let mut normalized = PacingPolicy::new(policy.delay_min_ms, policy.delay_max_ms);
        normalized.burst_every = policy.burst_every;
        Self {
            policy: normalized,
            sleep,
            entropy,
        }
    }
    pub fn active_policy(&self) -> PacingPolicy {
        self.policy
    }

    /// Only call this around ONE RPC that explicitly rejects before applying a write.
    /// Never wrap a multipart upload, META mutation, or another compound operation.
    pub fn retry_rpc<T>(
        &mut self,
        op: impl FnMut() -> Result<T, TelegramError>,
    ) -> Result<T, TelegramError> {
        retry_flood_wait(op, |duration| {
            self.policy.widen();
            (self.sleep)(duration);
        })
    }
    /// Honor a surfaced short server wait without replaying a possibly partial operation.
    pub fn wait_after_error(&mut self, error: &TelegramError) {
        if let TelegramError::FloodWait { seconds } = *error
            && seconds <= 60
        {
            self.policy.widen();
            progress::emit(Phase::FloodWait {
                seconds: seconds.max(1),
            });
            (self.sleep)(Duration::from_secs(u64::from(seconds.max(1))));
        }
    }
    fn pause(&mut self, completed: usize, total: usize) {
        if completed >= total || self.policy.delay_max_ms == 0 {
            return;
        }
        let lo = self.policy.delay_min_ms;
        let hi = self.policy.delay_max_ms;
        let span = hi - lo + 1;
        let threshold = span.wrapping_neg() % span;
        let mut n = (self.entropy)();
        while n < threshold {
            n = (self.entropy)();
        }
        let mut millis = lo + n % span;
        if self.policy.burst_every > 0 && completed.is_multiple_of(self.policy.burst_every) {
            // Never shorten an explicitly configured pause exceeding the burst cap.
            millis = millis.max(millis.saturating_mul(2).min(15_000));
        }
        progress::emit(Phase::BatchDelay {
            millis,
            next_index: completed + 1,
            total,
        });
        (self.sleep)(Duration::from_millis(millis));
    }
}

pub fn system_entropy() -> u64 {
    getrandom::u64().unwrap_or(u64::MAX)
}

#[derive(Debug)]
pub struct BunchOutcome<E> {
    pub succeeded: Vec<usize>,
    pub failed: Vec<(usize, E)>,
}

/// A queue invokes each item once. Only the item's explicitly rejected RPC may retry.
pub struct TelegramBunchQueue<Item> {
    items: Vec<Item>,
}
impl<Item> TelegramBunchQueue<Item> {
    pub fn new(items: impl IntoIterator<Item = Item>) -> Self {
        Self {
            items: items.into_iter().collect(),
        }
    }
    pub fn process<E>(
        self,
        pacer: &mut BunchPacer<'_>,
        stop_on_error: bool,
        mut label: impl FnMut(&Item) -> String,
        mut operation: impl FnMut(Item, usize, &mut BunchPacer<'_>) -> Result<(), E>,
    ) -> BunchOutcome<E> {
        let total = self.items.len();
        let mut outcome = BunchOutcome {
            succeeded: Vec::new(),
            failed: Vec::new(),
        };
        for (index, item) in self.items.into_iter().enumerate() {
            if index > 0 {
                pacer.pause(index, total);
            }
            progress::emit(Phase::BatchItem {
                index: index + 1,
                total,
                package: label(&item),
            });
            match operation(item, index + 1, pacer) {
                Ok(()) => outcome.succeeded.push(index + 1),
                Err(error) => {
                    outcome.failed.push((index + 1, error));
                    if stop_on_error {
                        break;
                    }
                }
            }
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamps_bounds_and_burst_and_never_sleeps_after_last() {
        let mut sleeps = Vec::new();
        let mut sleeper = |d: Duration| sleeps.push(d.as_millis());
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::new(100, 100), &mut sleeper, &mut entropy);
        let result = TelegramBunchQueue::new(0..10).process(
            &mut pacer,
            false,
            |i| i.to_string(),
            |_, _, _| Ok::<_, ()>(()),
        );
        assert_eq!(result.succeeded.len(), 10);
        assert!(result.failed.is_empty());
        assert_eq!(sleeps, vec![100, 100, 100, 100, 100, 100, 100, 200, 100]);
        assert_eq!(PacingPolicy::new(u64::MAX, u64::MAX).delay_max_ms, 60_000);
        assert_eq!(PacingPolicy::new(500, 400).delay_min_ms, 400);
    }
    #[test]
    fn adaptive_rpc_waits_do_not_replay_compound_items() {
        let mut sleeps = Vec::new();
        let mut sleeper = |d: Duration| sleeps.push(d.as_millis());
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::new(100, 100), &mut sleeper, &mut entropy);
        let mut compound_calls = 0;
        let mut rpc_calls = 0;
        let result = TelegramBunchQueue::new(0..2).process(
            &mut pacer,
            false,
            |_| "package".into(),
            |_, _, pacer| {
                compound_calls += 1;
                pacer.retry_rpc(|| {
                    rpc_calls += 1;
                    if rpc_calls == 1 {
                        Err(TelegramError::FloodWait { seconds: 4 })
                    } else {
                        Ok(())
                    }
                })
            },
        );
        assert!(result.failed.is_empty());
        assert_eq!(compound_calls, 2);
        assert_eq!(rpc_calls, 3);
        assert_eq!(pacer.active_policy().delay_min_ms, 150);
        assert_eq!(sleeps, vec![4000, 150]);
    }
    #[test]
    fn long_flood_and_ambiguous_write_are_not_retried() {
        let mut sleep = |_| panic!("must not sleep");
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::default(), &mut sleep, &mut entropy);
        for error in [
            TelegramError::FloodWait { seconds: 61 },
            TelegramError::TimeoutAfterWrite,
        ] {
            let mut calls = 0;
            assert!(
                pacer
                    .retry_rpc::<()>(|| {
                        calls += 1;
                        Err(error.clone())
                    })
                    .is_err()
            );
            assert_eq!(calls, 1);
        }
    }
    #[test]
    fn outcomes_stop_and_no_delay_for_empty_or_single() {
        let mut sleep = |_| panic!("must not sleep");
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::default(), &mut sleep, &mut entropy);
        let empty = TelegramBunchQueue::new(Vec::<u8>::new()).process(
            &mut pacer,
            false,
            |_| "empty".into(),
            |_, _, _| Ok::<_, ()>(()),
        );
        assert!(empty.succeeded.is_empty());
        let stopped = TelegramBunchQueue::new(0..3).process(
            &mut pacer,
            true,
            |_| "item".into(),
            |_, _, _| Err("failed"),
        );
        assert_eq!(stopped.failed, vec![(1, "failed")]);
    }
    #[test]
    fn failures_are_counted_and_remaining_items_continue_once() {
        let mut sleep = |_| {};
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::new(0, 0), &mut sleep, &mut entropy);
        let mut calls = Vec::new();
        let result = TelegramBunchQueue::new(0..3).process(
            &mut pacer,
            false,
            |_| "item".into(),
            |item, _, _| {
                calls.push(item);
                if item == 1 {
                    Err("partial operation")
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(calls, vec![0, 1, 2]);
        assert_eq!(result.succeeded, vec![1, 3]);
        assert_eq!(result.failed, vec![(2, "partial operation")]);
    }
    #[test]
    fn surfaced_flood_wait_honors_seconds_without_replay() {
        let mut waits = Vec::new();
        let mut sleep = |d: Duration| waits.push(d.as_secs());
        let mut entropy = || u64::MAX;
        let mut pacer = BunchPacer::new(PacingPolicy::default(), &mut sleep, &mut entropy);
        pacer.wait_after_error(&TelegramError::FloodWait { seconds: 60 });
        assert_eq!(pacer.active_policy().delay_max_ms, 5250);
        pacer.wait_after_error(&TelegramError::FloodWait { seconds: 61 });
        assert_eq!(waits, vec![60]);
    }
    #[test]
    fn burst_capped_without_shortening_explicit_long_pause() {
        for (configured, expected) in [(10_000, 15_000), (60_000, 60_000)] {
            let mut waits = Vec::new();
            let mut sleep = |d: Duration| waits.push(d.as_millis());
            let mut entropy = || u64::MAX;
            let mut pacer = BunchPacer::new(
                PacingPolicy::new(configured, configured),
                &mut sleep,
                &mut entropy,
            );
            pacer.pause(8, 10);
            assert_eq!(waits, vec![expected]);
        }
    }
    #[test]
    fn jitter_inclusive_and_adaptive_caps() {
        for sample in [0, 1, 2, u64::MAX] {
            let mut sleeps = Vec::new();
            let mut sleep = |d: Duration| sleeps.push(d.as_millis());
            let mut entropy = || sample.max(1);
            let mut pacer = BunchPacer::new(PacingPolicy::new(10, 12), &mut sleep, &mut entropy);
            pacer.pause(1, 2);
            assert!((10..=12).contains(&sleeps[0]));
        }
        let mut policy = PacingPolicy::default();
        for _ in 0..20 {
            policy.widen();
        }
        assert_eq!((policy.delay_min_ms, policy.delay_max_ms), (15_000, 15_000));
    }
}
