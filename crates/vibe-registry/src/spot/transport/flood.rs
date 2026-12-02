//! Retry an explicitly rejected RPC, never an ambiguous write or disconnect.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");
use super::TelegramError;
use crate::spot::progress::{self, Phase};
use std::time::Duration;
pub const MAX_AUTO_WAIT_SECS: u32 = 60;
pub const MAX_RETRIES: u8 = 2;
fn delay(error: &TelegramError, attempt: u8) -> Option<Duration> {
    if let TelegramError::FloodWait { seconds } = *error
        && seconds <= MAX_AUTO_WAIT_SECS
        && attempt < MAX_RETRIES
    {
        let seconds = seconds.max(1);
        progress::emit(Phase::FloodWait { seconds });
        Some(Duration::from_secs(seconds.into()))
    } else {
        None
    }
}
pub fn retry_flood_wait<T>(
    mut op: impl FnMut() -> Result<T, TelegramError>,
    mut sleep: impl FnMut(Duration),
) -> Result<T, TelegramError> {
    let mut attempt = 0;
    loop {
        match op() {
            Err(e) => match delay(&e, attempt) {
                Some(d) => {
                    attempt += 1;
                    sleep(d)
                }
                None => return Err(e),
            },
            ok => return ok,
        }
    }
}
pub async fn retry_flood_wait_async<T>(
    mut op: impl AsyncFnMut() -> Result<T, TelegramError>,
) -> Result<T, TelegramError> {
    let mut attempt = 0;
    loop {
        match op().await {
            Err(e) => match delay(&e, attempt) {
                Some(d) => {
                    attempt += 1;
                    tokio::time::sleep(d).await
                }
                None => return Err(e),
            },
            ok => return ok,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_short_explicit_floods_retry() {
        use std::sync::{Arc, Mutex};
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let _scope = progress::scope(Arc::new(move |p| sink.lock().unwrap().push(p)));
        for (seconds, failures, tries, sleeps) in [(5, 1, 2, 1), (120, 5, 1, 0), (5, 5, 3, 2)] {
            events.lock().unwrap().clear();
            let mut calls = 0;
            let mut waited = Vec::new();
            let r = retry_flood_wait(
                || {
                    calls += 1;
                    if calls <= failures {
                        Err(TelegramError::FloodWait { seconds })
                    } else {
                        Ok(())
                    }
                },
                |d| waited.push(d),
            );
            assert_eq!(r.is_ok(), tries > failures);
            assert_eq!(calls, tries);
            assert_eq!(waited, vec![Duration::from_secs(seconds.into()); sleeps]);
            assert_eq!(
                *events.lock().unwrap(),
                vec![Phase::FloodWait { seconds }; sleeps]
            );
        }
    }
}
